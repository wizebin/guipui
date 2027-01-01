//! Lines of text as they were laid out.

use std::ops::Range;

use crate::element::Each;
use crate::geometry::Rect;

/// Whether any of `text` is read from right to left.
pub fn has_leftward(text: &str) -> bool {
    text.chars().any(|letter| {
        matches!(letter, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFE}')
            || matches!(letter, '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}' | '\u{200F}' | '\u{202B}' | '\u{2067}')
    })
}

/// Whether this letter is drawn joined to the one beside it in most words.
fn joins(letter: char) -> bool {
    matches!(letter, '\u{600}'..='\u{8FF}' | '\u{900}'..='\u{A7F}' | '\u{1800}'..='\u{18AF}')
        || matches!(letter, '\u{200D}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFE}')
}

/// The letters, words or lines of a text that have something to draw, in the order they're read.
pub(crate) fn parts(text: &str, lines: &[TextLine], each: Each) -> Vec<(Range<usize>, Rect)> {
    let mut parts: Vec<(Range<usize>, Rect)> = Vec::new();
    for line in lines {
        let mut letters: Vec<&Letter> = line.letters.iter().collect();
        letters.sort_by_key(|letter| letter.part.start);
        let first = parts.len();
        let mut apart = true;
        for letter in letters {
            let Some(shown) = text.get(letter.part.clone()) else { continue };
            if shown.chars().all(char::is_whitespace) {
                apart = true;
                // What's under or behind a space goes with what's before it, or after it where a line begins.
                if let Some((part, _)) = parts[first..].last_mut() {
                    part.end = letter.part.end;
                }
                continue;
            }
            let rect = Rect::new(letter.left, line.top, letter.width, line.height);
            let goes_on = match each {
                Each::Line => true,
                Each::Word => !apart,
                Each::Letter => {
                    let before = text[..letter.part.start].chars().next_back();
                    !apart && before.is_some_and(joins) && shown.chars().next().is_some_and(joins)
                }
            };
            apart = false;
            match parts[first..].last_mut().filter(|_| goes_on) {
                Some((part, around)) => (part.end, *around) = (letter.part.end, around.around(&rect)),
                None => {
                    let start = if parts.len() == first { line.part.start } else { letter.part.start };
                    parts.push((start..letter.part.end, rect));
                }
            }
        }
    }
    parts
}

/// The smallest piece of text a caret goes round and not into, and where it is along its line.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    pub part: Range<usize>,
    pub left: f32,
    pub width: f32,
    pub size: f32,
    /// Read from right to left, as Hebrew and Arabic are.
    pub leftward: bool,
}

impl Letter {
    pub fn right(&self) -> f32 {
        self.left + self.width
    }

    fn before(&self) -> f32 {
        if self.leftward { self.right() } else { self.left }
    }

    /// A caret on one side of it, and whether that's after it rather than before.
    fn edge(&self, right: bool) -> (usize, bool) {
        if right == self.leftward { (self.part.start, false) } else { (self.part.end, true) }
    }

    fn after(&self) -> f32 {
        if self.leftward { self.left } else { self.right() }
    }
}

/// One line as it's shown. Its letters are in order from left to right, which isn't always the order they're read in.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub part: Range<usize>,
    pub top: f32,
    pub height: f32,
    pub baseline: f32,
    pub letters: Vec<Letter>,
    /// Whether the paragraph as a whole starts from the right.
    pub leftward: bool,
    /// Where the caret goes when there are no letters.
    pub empty_at: f32,
}

impl TextLine {
    fn last_read(&self) -> Option<&Letter> {
        self.letters.iter().max_by_key(|letter| letter.part.end)
    }

    /// The letter that starts at `index`, or that it's inside.
    pub fn letter_at(&self, index: usize) -> Option<&Letter> {
        self.letters.iter().find(|letter| letter.part.contains(&index))
    }

    /// How far along a caret before the letter at `index` goes.
    pub fn along(&self, index: usize) -> f32 {
        if let Some(letter) = self.letter_at(index) {
            return letter.before();
        }
        let read = self.letters.iter().filter(|letter| letter.part.end <= index).max_by_key(|letter| letter.part.end);
        match read {
            Some(letter) => letter.after(),
            None => self.letters.iter().min_by_key(|letter| letter.part.start).map_or(self.empty_at, Letter::before),
        }
    }

    /// How far along a caret after the letter that ends at `index` goes. It's elsewhere than before the next one where
    /// the text turns to be read the other way.
    pub(crate) fn along_after(&self, index: usize) -> f32 {
        let ending = self.letters.iter().find(|letter| letter.part.end == index);
        ending.map_or_else(|| self.along(index), Letter::after)
    }

    pub(crate) fn is_plain(&self) -> bool {
        !self.leftward && !self.letters.iter().any(|letter| letter.leftward)
    }

    /// Where a caret is after going over the letter beside it, whether it's then drawn after that letter, and which
    /// letter that was. None at the edge of the line.
    pub(crate) fn step(&self, index: usize, leans: bool, rightward: bool) -> Option<(usize, bool, &Letter)> {
        let ending = || self.letters.iter().position(|letter| letter.part.end == index);
        let starting = || self.letters.iter().position(|letter| letter.part.contains(&index));
        let ending = || ending().map(|place| if self.letters[place].leftward { place } else { place + 1 });
        let starting = || starting().map(|place| if self.letters[place].leftward { place + 1 } else { place });
        let gap = if leans { ending().or_else(starting) } else { starting().or_else(ending) }.unwrap_or(0);
        let letter = self.letters.get(if rightward { gap } else { gap.checked_sub(1)? })?;
        let (at, leans) = letter.edge(rightward);
        Some((at, leans, letter))
    }

    /// A caret at the far left or right of the line, and whether it's drawn after the letter there.
    pub(crate) fn end_on(&self, right: bool) -> (usize, bool) {
        let letter = if right { self.letters.last() } else { self.letters.first() };
        letter.map_or((self.part.start, false), |letter| letter.edge(right))
    }

    /// The top and height of a caret at `index`, which suits the size of the letters it's among.
    pub fn caret(&self, index: usize) -> (f32, f32) {
        let beside = self.letters.iter().find(|letter| letter.part.end == index).or_else(|| self.letter_at(index));
        self.of_size(beside.or_else(|| self.last_read()).map_or(self.height, |letter| letter.size))
    }

    /// The top and height that letters of `size` have on this line.
    pub(crate) fn of_size(&self, size: f32) -> (f32, f32) {
        if size >= self.height || size <= 0.0 {
            return (self.top, self.height);
        }
        (self.baseline - (self.baseline - self.top) * size / self.height, size)
    }

    /// Which index a caret nearest to `along` has.
    pub fn nearest(&self, along: f32) -> usize {
        self.nearest_side(along).0
    }

    pub(crate) fn nearest_side(&self, along: f32) -> (usize, bool) {
        let away = |letter: &&Letter| (letter.left - along).max(along - letter.right()).max(0.0);
        let Some(letter) = self.letters.iter().min_by(|one, other| away(one).total_cmp(&away(other))) else {
            return (self.part.start, false);
        };
        letter.edge(along > letter.left + letter.width * 0.5)
    }

    /// The stretches covered by the letters from `start` to `end`, each as where it begins and how wide it is. There can
    /// be several where text is read both ways.
    pub fn stretches(&self, start: usize, end: usize) -> Vec<(f32, f32)> {
        let mut stretches: Vec<(f32, f32)> = Vec::new();
        for letter in self.letters.iter().filter(|letter| letter.part.start < end && letter.part.end > start) {
            match stretches.last_mut() {
                Some((left, width)) if (*left + *width - letter.left).abs() < 0.5 => *width = letter.right() - *left,
                _ => stretches.push((letter.left, letter.width)),
            }
        }
        stretches
    }

    pub fn left(&self) -> f32 {
        self.letters.first().map_or(self.empty_at, |letter| letter.left)
    }

    pub fn right(&self) -> f32 {
        self.letters.last().map_or(self.empty_at, Letter::right)
    }
}
