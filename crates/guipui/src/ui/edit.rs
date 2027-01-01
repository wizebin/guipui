//! The app owns the text: an edit shows only once the app gives it back.

use std::fmt;
use std::iter::successors;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use unicode_segmentation::UnicodeSegmentation;

use crate::element::{InputContent, TextContent};
use crate::event::{Key, Modifiers, Response, Shortcut};
use crate::geometry::{Point, Rect};
use crate::id::NodeId;
use crate::paint::Color;
use crate::paint::display::Editing;
use crate::platform::{Cursor, Keyboard};
use crate::style::TextAlign;
use crate::text::commands::{Motion, TextCommand};
use crate::text::copied;
use crate::text::line::{TextLine, has_leftward};
use crate::text::plain_breaks;
use crate::text::plugin::{Edits, Mark, Plugin, PluginCommand, Writing};
use crate::text::rich::{HOLE, Restyle, RichText, TextStyle};
use crate::ui::Ui;
use crate::ui::code::{closing, first_letter, new_line, unspaced_part};
use crate::ui::cursors::{Part, Span, Work, joined};
use crate::ui::group::Together;
use crate::ui::layout::Content;
use crate::ui::tree::CARET_ROOM;
use crate::ui::wishes::Wish;

const CLICK_DISTANCE: f32 = 4.0;

pub(super) struct Edit {
    pub(super) caret: usize,
    pub(super) anchor: usize,
    others: Vec<Span>,
    scroll: AtomicU32,
    pub(super) undone: Vec<Was>,
    pub(super) redone: Vec<Was>,
    pub(super) typed_to: Option<usize>,
    aims: Vec<(usize, f32)>,
    /// Carets drawn after the letter before them and not before the one after, which can be on another line.
    leaning: Vec<usize>,
    known: Option<String>,
    offered: Option<String>,
    /// How what's typed next looks.
    pub(super) next: Option<TextStyle>,
    trial: Option<Trial>,
}

/// How things were before an edit that the application hasn't taken yet. It may never, as when it refuses a letter.
pub(super) struct Trial {
    text: String,
    spans: Vec<Span>,
    typed_to: Option<usize>,
    next: Option<TextStyle>,
    redone: Vec<Was>,
    kept: usize,
}

pub(super) struct Was {
    pub words: RichText,
    pub spans: Vec<Span>,
    pub step: u64,
}

/// Whether an application could have made one from the other, as by changing its case, spacing or length.
fn tidied(offered: &str, text: &str) -> bool {
    let bare =
        |words: &str| -> String { words.to_lowercase().chars().filter(|letter| letter.is_alphanumeric()).collect() };
    offered == text || {
        let (offered, text) = (bare(offered), bare(text));
        !text.is_empty() && offered.starts_with(&text)
    }
}

impl Edit {
    pub(super) fn can_undo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.redone.is_empty()
    }

    pub(super) fn next_step(&self, again: bool) -> Option<u64> {
        if again { self.redone.last() } else { self.undone.last() }.map(|was| was.step)
    }

    /// Whether there's a step once what the application refused is put back.
    pub(super) fn can_step(&self, text: &str, again: bool) -> bool {
        match (self.untaken(text), again) {
            (Some(trial), true) => !trial.redone.is_empty(),
            (Some(trial), false) => trial.kept > 0,
            (None, _) => self.next_step(again).is_some(),
        }
    }

    pub(super) fn keep_main(&mut self) {
        self.others.clear();
        self.typed_to = None;
    }

    pub(super) fn offer(&mut self, from: &str, text: &str) {
        self.known.get_or_insert_with(|| from.to_owned());
        self.offered = Some(text.to_owned());
    }

    pub(super) fn try_out(&mut self, text: &str, spans: Vec<Span>) {
        self.trial = Some(Trial {
            text: text.to_owned(),
            spans,
            typed_to: self.typed_to,
            next: self.next.clone(),
            redone: std::mem::take(&mut self.redone),
            kept: self.undone.len(),
        });
    }

    fn untaken(&self, text: &str) -> Option<&Trial> {
        self.trial.as_ref().filter(|trial| trial.text == text)
    }

    /// Forgets the oldest of what can be undone.
    pub(super) fn shorten(&mut self, most: usize) {
        if self.undone.len() > most {
            self.undone.remove(0);
            if let Some(trial) = &mut self.trial {
                trial.kept = trial.kept.saturating_sub(1);
            }
        }
    }

    fn put_back(&mut self) {
        let Some(Trial { spans, typed_to, next, redone, kept, .. }) = self.trial.take() else { return };
        let mut spans = spans.into_iter();
        if let Some(main) = spans.next() {
            (self.caret, self.anchor) = (main.caret, main.anchor);
        }
        self.others = spans.collect();
        (self.typed_to, self.next, self.redone) = (typed_to, next, redone);
        self.undone.truncate(kept);
    }

    /// A value that didn't come from editing is another's, so what was undone before would go into the wrong one.
    fn follow(&mut self, text: &str) {
        if self.known.as_deref().is_none_or(|known| known == text) {
            return;
        }
        if !self.offered.take().is_some_and(|offered| tidied(&offered, text)) {
            self.undone.clear();
            self.redone.clear();
            self.typed_to = None;
        }
        self.known = Some(text.to_owned());
        self.trial = None;
    }

    fn scroll(&self) -> f32 {
        f32::from_bits(self.scroll.load(Ordering::Relaxed))
    }
}

#[derive(Clone, PartialEq)]
pub struct Typing {
    pub id: NodeId,
    pub text: String,
    pub anchor: usize,
    pub caret: usize,
    pub multiline: bool,
    pub masked: bool,
    /// Not to be corrected, given capitals or learnt, as nothing masked is either.
    pub verbatim: bool,
    pub keyboard: Keyboard,
    pub several: bool,
    pub area: Rect,
}

impl fmt::Debug for Typing {
    fn fmt(&self, words: &mut fmt::Formatter) -> fmt::Result {
        let text: &dyn fmt::Debug = if self.masked { &"(masked)" } else { &self.text };
        let mut shown = words.debug_struct("Typing");
        shown.field("id", &self.id).field("text", text).field("anchor", &self.anchor).field("caret", &self.caret);
        shown.field("multiline", &self.multiline).field("masked", &self.masked);
        shown.field("verbatim", &self.verbatim).field("keyboard", &self.keyboard).field("several", &self.several);
        shown.field("area", &self.area).finish()
    }
}

pub(super) struct View {
    pub(super) shown: TextContent,
    pub(super) lines: Arc<[TextLine]>,
    composed: Option<(usize, usize)>,
    masked: Option<InputContent>,
}

impl View {
    pub(super) fn is_composing(&self) -> bool {
        self.composed.is_some()
    }

    pub(super) fn into_lines(self) -> Arc<[TextLine]> {
        self.lines
    }

    fn to_shown(&self, index: usize) -> usize {
        match (&self.masked, self.composed) {
            (Some(content), _) => content.shown_index(index),
            (None, Some((from, to))) if index > from => index + to - from,
            _ => index,
        }
    }

    fn to_text(&self, shown: usize) -> usize {
        match (&self.masked, self.composed) {
            (Some(content), _) => content.text_index(shown),
            (None, Some((from, to))) if shown >= to => shown - (to - from),
            (None, Some((from, _))) => shown.min(from),
            _ => shown,
        }
    }

    pub(super) fn place(&self, shown: usize) -> (usize, f32) {
        let number = self.lines.iter().rposition(|line| line.part.start <= shown).unwrap_or(0);
        (number, self.lines[number].along(shown))
    }

    fn place_leaning(&self, shown: usize, leans: bool) -> (usize, f32) {
        let before = self.lines.iter().rposition(|line| line.part.start < shown).filter(|_| leans);
        before.map_or_else(|| self.place(shown), |number| (number, self.lines[number].along_after(shown)))
    }

    fn can_lean(&self, shown: usize) -> bool {
        let ((line, along), (other, elsewhere)) = (self.place(shown), self.place_leaning(shown, true));
        line != other || (along - elsewhere).abs() > 0.01
    }

    /// One letter left or right as it's seen, and that letter.
    fn step(&self, shown: usize, leans: bool, rightward: bool) -> Option<(usize, bool, Option<Range<usize>>)> {
        let number = self.place_leaning(shown, leans).0;
        let line = &self.lines[number];
        let down = rightward != line.leftward;
        if let Some((at, leans, letter)) = line.step(shown, leans, rightward) {
            let goes_on = down && self.lines.get(number + 1).is_some_and(|next| next.part.start == at);
            return Some((at, leans && !goes_on && self.can_lean(at), Some(letter.part.clone())));
        }
        let beyond = |at: &usize| if down { Some(at + 1) } else { at.checked_sub(1) };
        let mut others = successors(beyond(&number), beyond).take_while(|at| *at < self.lines.len());
        // A caret can't be on a line with nothing on it, unless that's a paragraph.
        others.find_map(|other| {
            let (at, leans) = self.lines[other].end_on(down == self.lines[other].leftward);
            let leans = leans && self.can_lean(at);
            (self.place_leaning(at, leans).0 == other).then_some((at, leans, None))
        })
    }

    fn step_word(&self, shown: usize, leans: bool, rightward: bool) -> Option<(usize, bool)> {
        let text = &*self.shown.text;
        let word = |part: &Range<usize>| word_round(text, part.start);
        let leftward = |at: usize, leans: bool| self.lines[self.place_leaning(at, leans).0].leftward;
        let first = leftward(shown, leans);
        let (mut at, mut leaning, mut crossed) = self.step(shown, leans, rightward)?;
        // From the edge of a line read the other way, going on would lead back.
        for _ in 0..text.len() + self.lines.len() {
            if leftward(at, leaning) != first {
                break;
            }
            let Some((next, leans, letter)) = self.step(at, leaning, rightward) else { break };
            let done = |over: &Range<usize>| {
                !text[over.clone()].trim().is_empty() && letter.as_ref().is_none_or(|letter| word(letter) != word(over))
            };
            if crossed.as_ref().is_some_and(done) {
                break;
            }
            (at, leaning, crossed) = (next, leans, letter);
        }
        Some((at, leaning))
    }

    fn caret(&self, shown: usize, leans: bool) -> Rect {
        let (number, along) = self.place_leaning(shown, leans);
        let (top, height) = self.lines[number].caret(shown);
        Rect::new(along, top, 0.0, height)
    }

    /// Whether the end of what's selected is to the left of its start.
    fn is_turned(&self, (start, end): (usize, usize)) -> bool {
        let [(line, from), (other, to)] = [start, end].map(|at| self.place(self.to_shown(at)));
        line == other && to < from
    }

    fn wraps_at(&self, shown: usize) -> bool {
        self.lines.windows(2).any(|lines| lines[0].part.end == shown && lines[1].part.start == shown)
    }

    fn line_at(&self, down: f32) -> usize {
        // Between two lines it's the nearer one.
        let middle = |pair: &[TextLine]| (pair[0].top + pair[0].height + pair[1].top) * 0.5;
        let below = self.lines.windows(2).position(|pair| down < middle(pair));
        below.unwrap_or(self.lines.len().saturating_sub(1))
    }

    /// Where in the text is nearest, and whether a caret there is drawn after the letter before it.
    fn nearest(&self, line: usize, along: f32) -> (usize, bool) {
        let (shown, leans) = self.lines[line].nearest_side(along);
        (self.to_text(shown), leans && self.can_lean(shown))
    }

    pub(super) fn span(&self, line: usize) -> (usize, usize) {
        let part = &self.lines[line].part;
        (part.start, part.end)
    }

    fn spans(&self, start: usize, end: usize) -> Vec<Rect> {
        if start >= end {
            return Vec::new();
        }
        let mut boxes = Vec::new();
        for line in self.lines.iter().filter(|line| end > line.part.start && start <= line.part.end) {
            let mut stretches = line.stretches(start, end);
            // Shows a little past the line's end, so a selected empty line can be seen.
            if end > line.part.end {
                let past = line.height * 0.3;
                match (line.leftward, stretches.first_mut()) {
                    (_, None) => stretches.push((line.along(line.part.end), past)),
                    (true, Some((left, width))) => (*left, *width) = (*left - past, *width + past),
                    (false, _) => stretches.last_mut().into_iter().for_each(|(_, width)| *width += past),
                }
            }
            boxes.extend(stretches.into_iter().map(|(left, width)| Rect::new(left, line.top, width, line.height)));
        }
        boxes
    }
}

pub(super) struct Marked {
    id: NodeId,
    anchor: usize,
    caret: usize,
    pub(super) others: Vec<Span>,
    pub(super) together: Option<Box<Together>>,
}

impl Marked {
    pub(super) fn new(id: NodeId, anchor: usize, caret: usize) -> Marked {
        Marked { id, anchor, caret, others: Vec::new(), together: None }
    }

    pub(super) fn id(&self) -> NodeId {
        self.id
    }

    pub(super) fn caret(&self) -> usize {
        self.caret
    }

    pub(super) fn spans(&self) -> Vec<Span> {
        [Span::new(self.anchor, self.caret)].into_iter().chain(self.others.iter().copied()).collect()
    }

    pub(super) fn place(&mut self, spans: Vec<Span>) {
        let mut spans = joined(spans).into_iter();
        if let Some(main) = spans.next() {
            (self.anchor, self.caret, self.others) = (main.anchor, main.caret, spans.collect());
        }
    }

    pub(super) fn ends(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }
}

pub(super) fn keeps(letter: char, multiline: bool) -> bool {
    !letter.is_control() || (matches!(letter, '\n' | '\t') && multiline)
}

/// Text from elsewhere as a field can hold it.
pub(super) fn cleaned(text: &str, content: &InputContent) -> String {
    let lines = plain_breaks(text, "");
    let lines = match &content.code {
        Some(code) => lines.replace('\t', &code.indent).into(),
        None => lines,
    };
    lines.chars().map(|letter| if keeps(letter, content.multiline) { letter } else { ' ' }).collect()
}

pub(super) fn settle(text: &str, index: usize) -> usize {
    (0..=index.min(text.len())).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0)
}

/// Each word, and whatever is between them, with where it starts. Unicode keeps `garden.test` whole, but in names and
/// code each side of a dot is a word of its own. Numbers stay whole.
pub(super) fn words(text: &str) -> impl DoubleEndedIterator<Item = (usize, &str)> {
    text.split_word_bound_indices().flat_map(|(start, word)| {
        let dotted = word.contains(['.', ':']) && word.contains(char::is_alphabetic);
        let mut pieces = Vec::new();
        let mut from = 0;
        for (at, dot) in word.match_indices(['.', ':']).filter(|_| dotted && word.len() > 1) {
            pieces.extend([(start + from, &word[from..at]), (start + at, dot)]);
            from = at + dot.len();
        }
        pieces.push((start + from, &word[from..]));
        pieces.into_iter().filter(|(_, piece)| !piece.is_empty())
    })
}

pub(super) fn previous(text: &str, index: usize, by_word: bool) -> usize {
    let before = &text[..index];
    if by_word {
        let words = words(before).rev();
        return words.skip_while(|(_, word)| word.trim().is_empty()).map(|(start, _)| start).next().unwrap_or(0);
    }
    before.grapheme_indices(true).next_back().map_or(0, |(start, _)| start)
}

fn next(text: &str, index: usize, by_word: bool) -> usize {
    let after = &text[index..];
    let length = if by_word {
        let words = words(after).skip_while(|(_, word)| word.trim().is_empty());
        words.map(|(start, word)| start + word.len()).next().unwrap_or(after.len())
    } else {
        after.graphemes(true).next().map_or(0, str::len)
    };
    index + length
}

pub(super) fn word_round(text: &str, index: usize) -> (usize, usize) {
    let mut words = words(text).map(|(start, word)| (start, start + word.len()));
    words.rfind(|(start, _)| *start <= index).unwrap_or((0, text.len()))
}

fn words_to(text: &str, picked: (usize, usize), under: usize) -> (usize, usize) {
    if under < picked.0 {
        return (picked.1, word_round(text, under).0);
    }
    let last = word_round(text, previous(text, under, false)).1;
    (picked.0, last.max(picked.1))
}

pub(super) enum Taken {
    Own(TextCommand),
    Added(PluginCommand),
}

fn vertical(motion: Motion) -> bool {
    matches!(motion, Motion::Up | Motion::Down)
}

/// An arrow goes the way it points, whichever way the text is read. None where it's all read from left to right.
fn reach_seen(view: &View, caret: usize, leans: bool, motion: Motion) -> Option<(usize, bool)> {
    let shown = view.to_shown(caret);
    if view.lines[view.place_leaning(shown, leans).0].is_plain() {
        return None;
    }
    let reached = match motion {
        Motion::Left => view.step(shown, leans, false).map(|(at, leans, _)| (at, leans)),
        Motion::Right => view.step(shown, leans, true).map(|(at, leans, _)| (at, leans)),
        Motion::WordLeft => view.step_word(shown, leans, false),
        Motion::WordRight => view.step_word(shown, leans, true),
        _ => return None,
    };
    Some(reached.map_or((caret, leans), |(at, leans)| (view.to_text(at), leans)))
}

fn reach(
    content: &InputContent,
    view: Option<&View>,
    (caret, leans): (usize, bool),
    motion: Motion,
    aim: Option<f32>,
) -> (usize, bool) {
    let text = &*content.text.text;
    let Some(view) = view else {
        let reached = match motion {
            Motion::Left => previous(text, caret, false),
            Motion::Right => next(text, caret, false),
            Motion::WordLeft => previous(text, caret, true),
            Motion::WordRight => next(text, caret, true),
            Motion::LineStart | Motion::Start | Motion::Up => 0,
            Motion::LineEnd | Motion::End | Motion::Down => text.len(),
        };
        return (reached, false);
    };
    let (line, along) = view.place_leaning(view.to_shown(caret), leans);
    let along = aim.unwrap_or(along);
    match motion {
        Motion::Up if line > 0 => view.nearest(line - 1, along),
        Motion::Down if line + 1 < view.lines.len() => view.nearest(line + 1, along),
        Motion::LineStart => (view.to_text(view.span(line).0), false),
        Motion::LineEnd => (view.to_text(view.span(line).1), view.wraps_at(view.span(line).1)),
        _ => reach(content, None, (caret, false), motion, None),
    }
}

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn focused_input(&self) -> Option<(usize, InputContent)> {
        let index = self.focused_index()?;
        match &self.layout.nodes[index].content {
            Content::Input(content) if !self.layout.nodes[index].disabled => Some((index, content.clone())),
            _ => None,
        }
    }

    pub(super) fn ends(&self, id: NodeId, text: &str) -> (usize, usize) {
        if let Some(trial) = self.edits.get(&id).and_then(|edit| edit.untaken(text)) {
            return (trial.spans[0].caret, trial.spans[0].anchor);
        }
        match self.edits.get(&id) {
            Some(edit) => (settle(text, edit.caret), settle(text, edit.anchor)),
            None => (text.len(), text.len()),
        }
    }

    pub(super) fn spans(&self, id: NodeId, text: &str) -> Vec<Span> {
        if let Some(trial) = self.edits.get(&id).and_then(|edit| edit.untaken(text)) {
            return trial.spans.clone();
        }
        let (caret, anchor) = self.ends(id, text);
        let mut spans = vec![Span::new(anchor, caret)];
        if let Some(edit) = self.edits.get(&id).filter(|edit| !edit.others.is_empty()) {
            spans.extend(edit.others.iter().map(|span| Span::new(settle(text, span.anchor), settle(text, span.caret))));
            return joined(spans);
        }
        spans
    }

    pub(super) fn place_all(&mut self, id: NodeId, spans: Vec<Span>) {
        if !spans.is_empty() {
            self.settle_trial(id);
            self.place_edited(id, spans);
        }
    }

    pub(super) fn place_edited(&mut self, id: NodeId, spans: Vec<Span>) -> &mut Edit {
        self.undrawn = true;
        self.steady();
        let mut spans = joined(spans).into_iter();
        let main = spans.next().unwrap_or(Span::at(0));
        let edit = self.edit_mut(id);
        (edit.caret, edit.anchor, edit.typed_to) = (main.caret, main.anchor, None);
        edit.others = spans.collect();
        edit.aims.clear();
        edit.leaning.clear();
        edit.next = None;
        edit
    }

    /// Anything done to a field while its value is still as it was means that the last edit was refused.
    pub(super) fn settle_trial(&mut self, id: NodeId) {
        let Some(Content::Input(content)) = self.layout.get(id).map(|node| &node.content) else { return };
        if let Some(edit) = self.edits.get_mut(&id).filter(|edit| edit.untaken(&content.text.text).is_some()) {
            edit.put_back();
        }
    }

    pub(super) fn edit_mut(&mut self, id: NodeId) -> &mut Edit {
        self.edits.entry(id).or_insert_with(|| Edit {
            caret: 0,
            anchor: 0,
            others: Vec::new(),
            scroll: AtomicU32::new(0f32.to_bits()),
            undone: Vec::new(),
            redone: Vec::new(),
            typed_to: None,
            aims: Vec::new(),
            leaning: Vec::new(),
            known: None,
            offered: None,
            next: None,
            trial: None,
        })
    }

    pub(super) fn place_caret(&mut self, id: NodeId, caret: usize, anchor: usize) {
        self.unlink();
        self.whole_words = false;
        self.place_all(id, vec![Span::new(anchor, caret)]);
    }

    pub(super) fn view(&self, index: usize, content: &InputContent) -> View {
        let node = &self.layout.nodes[index];
        let text = &content.text.text;
        let (caret, _) = self.ends(node.id, text);
        let composing =
            self.composing.as_ref().filter(|(id, _)| *id == node.id && self.focus == Some(*id) && !content.masked);
        let (shown, composed) = match composing {
            Some((_, composing)) => {
                let whole = format!("{}{composing}{}", &text[..caret], &text[caret..]);
                let spans = content.text.spans.as_ref().map(|spans| spans.moved(&(caret..caret), composing.len()));
                let shown = TextContent { text: whole.into(), spans, ..content.text.clone() };
                (shown, Some((caret, caret + composing.len())))
            }
            None => (content.shown(), None),
        };
        let laid_out = match content.is_empty() && composed.is_none() {
            true => TextContent { text: "".into(), ..shown.clone() },
            false => shown.clone(),
        };
        let lines = self.measure.lines(&laid_out, self.wide_for(content, &laid_out, node.content_rect().width));
        View { shown, lines, composed, masked: content.masked.then(|| content.clone()) }
    }

    pub(super) fn wide(&self, index: usize) -> f32 {
        let node = &self.layout.nodes[index];
        match &node.content {
            Content::Input(content) => match content.is_empty() {
                true => self.wide_for(content, &content.shown(), node.content_rect().width),
                false => {
                    let view = self.view(index, content);
                    self.wide_for(content, &view.shown, node.content_rect().width)
                }
            },
            _ => node.rect.width,
        }
    }

    /// Text on one line that isn't against the left needs to know where the right is, for as long as it fits.
    fn wide_for(&self, content: &InputContent, shown: &TextContent, inside: f32) -> f32 {
        let wraps = content.multiline && content.code.is_none();
        let from_left = || shown.align == TextAlign::Start && !has_leftward(&shown.text);
        if wraps || (!content.multiline && !from_left() && self.measure.measure(shown, f32::INFINITY).width <= inside) {
            inside
        } else {
            f32::INFINITY
        }
    }

    pub(super) fn editing(&self) -> Option<Editing> {
        let (index, content) = self.menu_input().or_else(|| self.focused_input())?;
        Some(self.editing_at(index, &content))
    }

    pub(super) fn all_editing(&self) -> Vec<Editing> {
        let Some((index, content)) = self.menu_input().or_else(|| self.focused_input()) else { return Vec::new() };
        self.sites(index, &content).iter().map(|(index, content)| self.editing_at(*index, content)).collect()
    }

    fn editing_at(&self, index: usize, content: &InputContent) -> Editing {
        let node = &self.layout.nodes[index];
        let text = &content.text.text;
        let spans = self.spans(node.id, text);
        let view = self.view(index, content);
        let leans = |span: &Span| view.composed.is_none() && self.leans(node.id, span.caret);
        let carets = spans[1..].iter().map(|span| view.caret(view.to_shown(span.caret), leans(span))).collect();
        let caret = view.composed.map_or_else(|| view.to_shown(spans[0].caret), |(_, to)| to);
        let (caret_line, caret_x) = view.place_leaning(caret, leans(&spans[0]));
        let line = &view.lines[caret_line];
        let caret_rect = view.caret(caret, leans(&spans[0]));
        let selection = match view.composed {
            Some(_) => Vec::new(),
            None => {
                let boxes = |span: &Span| view.spans(view.to_shown(span.start()), view.to_shown(span.end()));
                spans.iter().flat_map(boxes).collect()
            }
        };
        let composed =
            view.composed.and_then(|(from, to)| view.spans(from, to).first().map(|part| (view.shown.clone(), *part)));
        let inner = node.content_rect();
        let stored = self.edits.get(&node.id).map_or(0.0, Edit::scroll);
        let (scroll, offset) = if content.multiline {
            let tall = view.lines.last().map_or(0.0, |last| last.top + last.height);
            let furthest = (tall - inner.height).max(0.0);
            let scroll = stored.min(line.top).max(line.top + line.height - inner.height).clamp(0.0, furthest);
            (scroll, Point::new(0.0, scroll))
        } else {
            let long = line.right();
            let furthest = (long - inner.width + CARET_ROOM).max(0.0);
            let scroll = stored.min(caret_x).max(caret_x - inner.width + CARET_ROOM).clamp(0.0, furthest);
            (scroll, Point::new(scroll, 0.0))
        };
        if let Some(edit) = self.edits.get(&node.id) {
            edit.scroll.store(scroll.to_bits(), Ordering::Relaxed);
        }
        Editing { id: node.id, caret: caret_rect, carets, selection, scroll: offset, composed, lit: !self.blink.hidden }
    }

    pub(super) fn replace(
        &mut self,
        index: usize,
        content: &InputContent,
        start: usize,
        end: usize,
        with: &str,
    ) -> Response<M> {
        self.unlink();
        let parts = vec![Part { start, end, with: with.to_owned() }];
        self.change_all(vec![Work { index, content: content.clone(), parts, after: None, styled: None }])
    }

    pub(super) fn replace_each(
        &mut self,
        sites: Vec<(usize, InputContent)>,
        part: impl Fn(&InputContent, &Span) -> Part,
    ) -> Response<M> {
        let work = |(index, content): (usize, InputContent)| {
            let parts = self.spans_at(index, &content).iter().map(|span| part(&content, span)).collect();
            Work { index, content, parts, after: None, styled: None }
        };
        let works = sites.into_iter().map(work).collect();
        self.change_all(works)
    }

    pub(super) fn compose(&mut self, composing: String) -> Option<Response<M>> {
        self.composing = None;
        let (index, _) = self.focused_input()?;
        let id = self.layout.nodes[index].id;
        self.composing = Some((id, composing)).filter(|(_, composing)| !composing.is_empty());
        self.undrawn = true;
        Some(Response::consumed())
    }

    pub(super) fn edit_typed(&mut self, typed: &str) -> Option<Response<M>> {
        let (index, content) = self.focused_input()?;
        self.composing = None;
        let typed: String = typed.chars().filter(|letter| !letter.is_control()).collect();
        self.tab_leaves = None;
        if let Some(edits) = self.asked(index, &content, &typed) {
            let work = self.planned(index, content, edits);
            return Some(self.change_all(vec![work]));
        }
        Some(self.replace_each(self.sites(index, &content), |content, span| match &content.code {
            Some(code) => closing(&content.text.text, span, &typed, code),
            None => Part::over(span, &typed),
        }))
    }

    pub(super) fn own_command(&self, pressed: &Shortcut, usable: impl Fn(TextCommand) -> bool) -> Option<TextCommand> {
        let mut usable = TextCommand::all().filter(|command| usable(*command));
        usable.find(|command| match self.keymap.all(command.name()) {
            Some(chosen) => chosen.contains(pressed),
            None => command.shortcuts().contains(pressed),
        })
    }

    pub(super) fn text_bound(&self, index: usize, content: &InputContent, pressed: &Shortcut) -> Option<Taken> {
        let plugins = self.layout.nodes[index].handlers.as_ref().map_or(&[][..], |handlers| &handlers.plugins);
        let added = plugins.iter().flat_map(|plugin| &plugin.commands).find(|command| {
            let usual = command.shortcut.as_slice();
            self.keymap.all(&command.name).unwrap_or(usual).contains(pressed)
        });
        if let Some(added) = added {
            return Some(Taken::Added(added.clone()));
        }
        let usable = |command: TextCommand| match command {
            TextCommand::CursorAbove | TextCommand::CursorBelow | TextCommand::NewLine => content.multiline,
            TextCommand::Bold | TextCommand::Italic | TextCommand::Underline => content.rich,
            TextCommand::Move(motion) | TextCommand::Select(motion) if vertical(motion) => content.multiline,
            command => content.code.is_some() || !command.only_for_code(),
        };
        let chosen = |command: TextCommand| self.keymap.all(command.name()).is_some_and(|keys| keys.contains(pressed));
        let own = self.own_command(pressed, |command| usable(command) && chosen(command));
        if own.is_none() && self.is_chosen(pressed) {
            return None;
        }
        own.or_else(|| self.own_command(pressed, usable)).map(Taken::Own)
    }

    pub(super) fn edit_key(&mut self, key: Key) -> Option<Response<M>> {
        let (index, content) = self.focused_input()?;
        let id = self.layout.nodes[index].id;
        let modifiers = self.modifiers;
        if content.code.is_some() {
            let leaves = std::mem::take(&mut self.tab_leaves) == Some(id);
            if key == Key::Escape {
                self.tab_leaves = Some(id);
                return None;
            }
            if key == Key::Tab && leaves {
                return None;
            }
        }
        let submit = self.layout.nodes[index].handlers.as_ref().and_then(|handlers| handlers.submit.clone());
        let alone = content.enter_submits && modifiers == Modifiers::NONE;
        let submits = key == Key::Enter && (!content.multiline || alone || modifiers.control || modifiers.meta);
        if let Some(submit) = submit.filter(|_| submits) {
            return Some(self.answer(self.at_once(self.layout.nodes[index].id, submit)));
        }
        match self.text_bound(index, &content, &Shortcut { key, modifiers })? {
            Taken::Own(command) => {
                self.warn_of_clash(command, Shortcut { key, modifiers });
                let response = self.edit_command(index, &content, command);
                self.did = response.consumed.then(|| command.name().into());
                Some(response).filter(|response| response.consumed)
            }
            Taken::Added(command) => {
                self.did = Some(command.name.clone());
                let works = |ui: &Ui<M>, (index, content): (usize, InputContent)| {
                    let edits = (command.run)(&ui.writing(index, &content));
                    ui.planned(index, content, edits)
                };
                let sites = self.sites(index, &content);
                let works = sites.into_iter().map(|site| works(self, site)).collect();
                Some(self.change_all(works))
            }
        }
    }

    /// Copying and the like are meant to be the text's, but few know what a code editor takes.
    fn warn_of_clash(&mut self, command: TextCommand, pressed: Shortcut) {
        if !command.only_for_code() || self.clashes.contains(&pressed) {
            return;
        }
        let Some(name) = self.bound(&pressed).and_then(|bound| bound.name) else { return };
        self.clashes.push(pressed);
        log::warn!(
            "{pressed} is for both {name:?} and the code editor's {:?}, which has it while it's typed in. A keymap can change either",
            command.name()
        );
    }

    pub fn run_text_command(&mut self, command: TextCommand) -> Response<M> {
        self.refresh();
        let Some((index, content)) = self.focused_input() else { return Response::ignored() };
        let mut response = self.edit_command(index, &content, command);
        self.report(&mut response.messages);
        response
    }

    pub(super) fn writing<'text>(&self, index: usize, content: &'text InputContent) -> Writing<'text> {
        let id = self.layout.nodes[index].id;
        let shows = self.focus == Some(id) || self.linked.contains(&id);
        let spans = if shows { self.spans_at(index, content) } else { Vec::new() };
        Writing { text: &content.text.text, cursors: spans.iter().map(|span| (span.anchor, span.caret)).collect() }
    }

    fn asked(&self, index: usize, content: &InputContent, typed: &str) -> Option<Edits> {
        let handlers = self.layout.nodes[index].handlers.as_ref()?;
        let hears = handlers.plugins.iter().filter_map(|plugin| plugin.typing.as_ref());
        let alone = !content.masked && self.sites(index, content).len() == 1;
        hears.filter(|_| alone).find_map(|typing| typing(&self.writing(index, content), typed))
    }

    fn planned(&self, index: usize, content: InputContent, edits: Edits) -> Work {
        let text = &content.text.text;
        let mut parts: Vec<Part> = Vec::new();
        for (Range { start, end }, with) in edits.replace {
            let overlaps = parts.iter().any(|part| start < part.end && part.start < end);
            if text.get(start..end).is_some() && !overlaps {
                parts.push(Part { start, end, with });
            }
        }
        let kept = || self.spans_at(index, &content).iter().map(|span| span.carried(&parts)).collect();
        let asked = edits.cursors.filter(|cursors| !cursors.is_empty());
        let spans = asked.map(|cursors| cursors.into_iter().map(|(anchor, caret)| Span::new(anchor, caret)).collect());
        let after = Some(spans.unwrap_or_else(kept));
        Work { index, parts, after, content, styled: None }
    }

    pub(super) fn under_text(&self, index: usize) -> Vec<(Rect, Color)> {
        let node = &self.layout.nodes[index];
        let marking = |plugin: &Plugin| plugin.marks.clone();
        let marks: Vec<_> = match &node.handlers {
            Some(handlers) => handlers.plugins.iter().filter_map(marking).collect(),
            None => return Vec::new(),
        };
        if marks.is_empty() {
            return Vec::new();
        }
        let (view, found): (View, Vec<Mark>) = match &node.content {
            Content::Input(content) if !content.masked && !content.is_empty() => {
                let view = self.view(index, content);
                if view.is_composing() {
                    return Vec::new();
                }
                let writing = self.writing(index, content);
                (view, marks.iter().flat_map(|marks| marks(&writing)).collect())
            }
            Content::Text(content) => {
                let Some(view) = self.text_view(index) else { return Vec::new() };
                let spans = self.marked.as_ref().filter(|marked| marked.id == node.id).map(Marked::spans);
                let cursors = spans.iter().flatten().map(|span| (span.anchor, span.caret)).collect();
                let writing = Writing { text: &content.text, cursors };
                (view, marks.iter().flat_map(|marks| marks(&writing)).collect())
            }
            _ => return Vec::new(),
        };
        let corner = match &node.content {
            Content::Input(content) if content.multiline => {
                node.content_rect().y - self.edits.get(&node.id).map_or(0.0, Edit::scroll)
            }
            Content::Input(_) => node.rect.y,
            _ => node.content_rect().y,
        };
        let (top, bottom) = (node.own_clip().y - corner, node.own_clip().bottom() - corner);
        let first = view.lines.iter().position(|line| line.top + line.height >= top).unwrap_or(0);
        let last = view.lines.iter().rposition(|line| line.top <= bottom).unwrap_or(first).max(first);
        let seen = view.span(first).0..=view.span(last).1;
        let shown = |mark: Mark| {
            let boxes = view.spans(mark.bytes.start, mark.bytes.end);
            boxes.into_iter().map(move |rect| (rect, mark.color))
        };
        let seen = |mark: &Mark| mark.bytes.start <= *seen.end() && mark.bytes.end >= *seen.start();
        found.into_iter().filter(seen).flat_map(shown).collect()
    }

    fn move_cursors(
        &mut self,
        sites: Vec<(usize, InputContent)>,
        motion: Motion,
        selects: bool,
    ) -> Option<Response<M>> {
        let mut all = Vec::new();
        let mut moved = false;
        for (index, content) in &sites {
            let view = (content.multiline || has_leftward(&content.text.text)).then(|| self.view(*index, content));
            let id = self.layout.nodes[*index].id;
            let aims = self.edits.get(&id).map(|edit| edit.aims.clone()).unwrap_or_default();
            let (mut spans, mut aimed, mut leaning) = (self.spans_at(*index, content), Vec::new(), Vec::new());
            for span in &mut spans {
                let aim = aims.iter().find(|(caret, _)| *caret == span.caret).map(|(_, aim)| *aim);
                let leant = self.leans(id, span.caret);
                let seen = view.as_ref().and_then(|view| reach_seen(view, span.caret, leant, motion));
                let logical = || reach(content, view.as_ref(), (span.caret, leant), motion, aim);
                let (mut caret, mut leans) = seen.unwrap_or_else(logical);
                if !selects && !span.is_empty() && matches!(motion, Motion::Left | Motion::Right) {
                    let ends = (span.start(), span.end());
                    let turned = view.as_ref().is_some_and(|view| view.is_turned(ends));
                    caret = if (motion == Motion::Left) != turned { ends.0 } else { ends.1 };
                    leans = false;
                }
                if motion == Motion::LineStart && content.code.is_some() {
                    caret = first_letter(&content.text.text, caret, span.caret);
                }
                if let Some(view) = view.as_ref().filter(|_| vertical(motion)) {
                    let from = view.place_leaning(view.to_shown(span.caret), leant).1;
                    aimed.push((caret, aim.unwrap_or(from)));
                }
                moved |= (caret, leans) != (span.caret, leant);
                leaning.extend(leans.then_some(caret));
                *span = Span::new(if selects { span.anchor } else { caret }, caret);
            }
            all.push((id, spans, aimed, leaning));
        }
        let arrow = matches!(motion, Motion::Left | Motion::Right | Motion::Up | Motion::Down);
        let alone = all.iter().map(|(_, spans, ..)| spans.len()).sum::<usize>() == 1;
        if self.options.arrows_leave_text && arrow && alone && !selects && !moved {
            return None;
        }
        self.whole_words = false;
        self.reveals_caret = true;
        for (id, spans, aimed, leaning) in all {
            self.place_all(id, spans);
            let edit = self.edit_mut(id);
            (edit.aims, edit.leaning) = (aimed, leaning);
        }
        Some(Response::consumed())
    }

    fn delete(&mut self, sites: Vec<(usize, InputContent)>, motion: Motion) -> Response<M> {
        let work = |(index, content): (usize, InputContent)| {
            let view = content.multiline.then(|| self.view(index, &content));
            let part = |span: &Span| {
                if !span.is_empty() {
                    return Part::over(span, "");
                }
                let unspaced = content.code.as_ref().filter(|_| motion == Motion::Left);
                if let Some(part) = unspaced.and_then(|code| unspaced_part(&content.text.text, span, code)) {
                    return part;
                }
                let leans = self.leans(self.layout.nodes[index].id, span.caret);
                let (mut to, _) = reach(&content, view.as_ref(), (span.caret, leans), motion, None);
                // At the end of a line already, it joins the next one.
                if to == span.caret {
                    to = match motion {
                        Motion::LineStart => previous(&content.text.text, to, false),
                        Motion::LineEnd => next(&content.text.text, to, false),
                        _ => to,
                    };
                }
                Part::over(&Span::new(span.caret, to), "")
            };
            let parts = self.spans_at(index, &content).iter().map(part).collect();
            Work { index, parts, after: None, content, styled: None }
        };
        let works = sites.into_iter().map(work).collect();
        self.change_all(works)
    }

    fn add_cursor_beside(&mut self, sites: &[(usize, InputContent)], above: bool) {
        for (index, content) in sites.iter().filter(|(_, content)| content.multiline) {
            let view = self.view(*index, content);
            let mut spans = self.spans_at(*index, content);
            let carets = spans.iter().map(|span| span.caret);
            let Some(edge) = (if above { carets.min() } else { carets.max() }) else { continue };
            let (line, along) = view.place(view.to_shown(edge));
            let beside =
                if above { line.checked_sub(1) } else { Some(line + 1).filter(|line| *line < view.lines.len()) };
            if let Some(beside) = beside {
                spans.insert(0, Span::at(view.nearest(beside, along).0));
                self.place_all(self.layout.nodes[*index].id, spans);
            }
        }
    }

    pub(super) fn edit_command(&mut self, index: usize, content: &InputContent, command: TextCommand) -> Response<M> {
        if self.keeps_from(command) {
            return Response::ignored();
        }
        let sites = self.sites(index, content);
        match command {
            TextCommand::Undo => return self.step_history(index, false),
            TextCommand::Redo => return self.step_history(index, true),
            TextCommand::Bold => return self.restyle(sites, &Restyle::Toggle(TextStyle::new().bold())),
            TextCommand::Italic => return self.restyle(sites, &Restyle::Toggle(TextStyle::new().italic())),
            TextCommand::Underline => return self.restyle(sites, &Restyle::Toggle(TextStyle::new().underline())),
            TextCommand::Cut => {
                self.copy(&sites);
                return self.replace_each(sites, |_, span| Part::over(span, ""));
            }
            TextCommand::Copy => self.copy(&sites),
            TextCommand::Paste => {
                let pasted = self.platform.read_clipboard().unwrap_or_default();
                let styled =
                    sites.iter().any(|(_, content)| content.rich).then(|| self.copied_styles(&pasted)).flatten();
                let works = self.paste_works(sites, &pasted, styled);
                return self.change_all(works);
            }
            TextCommand::SelectAll => {
                for (index, content) in sites {
                    self.place_all(self.layout.nodes[index].id, vec![Span::new(0, content.text.text.len())]);
                }
            }
            TextCommand::SelectNext if !self.select_next(index, content) => return Response::ignored(),
            TextCommand::SelectMatches if !self.select_matches(index, content) => return Response::ignored(),
            TextCommand::SelectNext | TextCommand::SelectMatches | TextCommand::Close => {}
            TextCommand::Move(motion) => {
                return self.move_cursors(sites, motion, false).unwrap_or_else(Response::ignored);
            }
            TextCommand::Select(motion) => {
                return self.move_cursors(sites, motion, true).unwrap_or_else(Response::ignored);
            }
            TextCommand::Delete(motion) => return self.delete(sites, motion),
            TextCommand::CursorAbove | TextCommand::CursorBelow => {
                self.add_cursor_beside(&sites, command == TextCommand::CursorAbove);
                self.reveals_caret = true;
            }
            TextCommand::NewLine => {
                let sites = sites.into_iter().filter(|(_, content)| content.multiline).collect();
                return self.replace_each(sites, |content, span| match &content.code {
                    Some(code) => new_line(&content.text.text, span, code),
                    None => Part::over(span, "\n"),
                });
            }
            command => return self.edit_lines(sites, command),
        }
        Response::consumed()
    }

    fn copy(&mut self, sites: &[(usize, InputContent)]) {
        let picked = self.picked_text(sites);
        if picked.is_empty() || sites.iter().any(|(_, content)| content.masked) {
            return;
        }
        match self.picked_styles(sites).filter(|styled| !styled.spans().is_empty()) {
            Some(styled) => {
                let (written, html) = (copied::written(&styled), copied::html(&styled));
                self.platform
                    .write_kinds(&picked, &[(copied::KIND, written.as_bytes()), (copied::HTML, html.as_bytes())]);
            }
            None => self.platform.write_clipboard(&picked),
        }
    }

    /// What was copied from a field like this one, if that's still what's on the clipboard.
    fn copied_styles(&mut self, pasted: &str) -> Option<RichText> {
        let written = String::from_utf8(self.platform.read_kind(copied::KIND)?).ok()?;
        copied::read_back(&written).filter(|styled| plain_breaks(styled.text(), "") == plain_breaks(pasted, ""))
    }

    /// Selects a part of a field, by the bytes of its text, and focuses it. In text that's only for reading it's marked.
    /// `update` can select in a value that it's only now setting. False if there's nothing with the key yet.
    pub fn select(&mut self, key: &str, part: Range<usize>) -> bool {
        self.wish(Wish::Select(key.to_owned(), part))
    }

    pub(super) fn select_now(&mut self, key: &str, part: Range<usize>) -> bool {
        self.refresh();
        let Some(node) = self.layout.find(key).filter(|node| !node.disabled) else { return false };
        let id = node.id;
        if let Content::Input(content) = &node.content {
            let text = content.text.text.clone();
            let (start, end) = (settle(&text, part.start), settle(&text, part.end.max(part.start)));
            self.set_focus(Some(id));
            self.place_caret(id, end, start);
            self.reveals_caret = true;
            return true;
        }
        let Some(text) = node.text().filter(|_| node.selectable) else { return false };
        let (start, end) = (settle(text, part.start), settle(text, part.end.max(part.start)));
        self.mark(id, start, end);
        true
    }

    fn leans(&self, id: NodeId, caret: usize) -> bool {
        self.edits.get(&id).is_some_and(|edit| edit.leaning.contains(&caret))
    }

    pub(super) fn index_under(&self, index: usize, content: &InputContent, position: Point) -> usize {
        self.side_under(index, content, position).0
    }

    fn side_under(&self, index: usize, content: &InputContent, position: Point) -> (usize, bool) {
        if content.is_empty() {
            return (0, false);
        }
        let node = &self.layout.nodes[index];
        let inner = node.content_rect();
        let local = self.own_point(index, position);
        let scroll = self.edits.get(&node.id).map_or(0.0, Edit::scroll);
        let view = self.view(index, content);
        let (across, down) = match content.multiline {
            true => (local.x - inner.x, local.y - inner.y + scroll),
            false => (local.x - inner.x + scroll, 0.0),
        };
        view.nearest(view.line_at(down), across)
    }

    pub(super) fn edit_press(&mut self, index: usize, position: Point) -> bool {
        let Content::Input(content) = &self.layout.nodes[index].content else { return false };
        if self.layout.nodes[index].disabled {
            return false;
        }
        let content = content.clone();
        let id = self.layout.nodes[index].id;
        let count = self.count_click(position);
        let adding = self.adds_cursor(index, &content);
        let text = &content.text.text;
        let (under, leans) = self.side_under(index, &content, position);
        // This may scroll the field into view, and then neither the place pressed nor the index means what it did.
        if !adding {
            self.focus_pressed(id);
        }
        let (_, anchor) = self.ends(id, text);
        let picked = Self::word_or_all(text, under, count);
        self.picked = (count > 1).then_some((picked.anchor, picked.caret));
        match count {
            1 if adding => self.toggle_cursor(index, &content, under),
            1 if self.modifiers.shift => self.place_caret(id, under, anchor),
            1 => self.place_caret(id, under, under),
            _ if adding => self.move_main(id, text, picked),
            _ => self.place_caret(id, picked.caret, picked.anchor),
        }
        if leans && count == 1 && !adding {
            self.edit_mut(id).leaning = vec![under];
        }
        true
    }

    fn move_main(&mut self, id: NodeId, text: &str, to: Span) {
        let mut spans = self.spans(id, text);
        spans[0] = to;
        self.place_all(id, spans);
    }

    pub(super) fn edit_drag(&mut self, index: usize, position: Point) {
        let Content::Input(content) = &self.layout.nodes[index].content else { return };
        let content = content.clone();
        let id = self.layout.nodes[index].id;
        let (caret, anchor) = self.ends(id, &content.text.text);
        let under = self.index_under(index, &content, position);
        let to = match self.picked {
            Some(picked) => words_to(&content.text.text, picked, under),
            None => (anchor, under),
        };
        if to != (anchor, caret) {
            self.move_main(id, &content.text.text, Span::new(to.0, to.1));
            self.reveals_caret = content.code.is_some();
        }
    }

    pub(super) fn show_caret(&mut self) {
        if !std::mem::take(&mut self.reveals_caret) {
            return;
        }
        if let Some(id) = self.focused_input().map(|(index, _)| self.layout.nodes[index].id) {
            self.show_caret_in(id);
        }
    }

    pub(super) fn show_caret_in(&mut self, id: NodeId) {
        self.reveal(id, |ui, index| {
            let node = &ui.layout.nodes[index];
            let Content::Input(content) = &node.content else { return node.rect };
            let editing = ui.editing_at(index, content);
            let inner = node.content_rect();
            editing.caret.translate(Point::new(inner.x - editing.scroll.x, inner.y - editing.scroll.y))
        });
    }

    pub(super) fn text_view(&self, index: usize) -> Option<View> {
        let node = &self.layout.nodes[index];
        let Content::Text(content) = &node.content else { return None };
        let lines = self.measure.lines(content, node.content_rect().width);
        node.selectable.then(|| View { shown: content.clone(), lines, composed: None, masked: None })
    }

    pub(super) fn mark_under(&self, index: usize, view: &View, position: Point) -> usize {
        let inner = self.layout.nodes[index].content_rect();
        let local = self.own_point(index, position);
        view.nearest(view.line_at(local.y - inner.y), local.x - inner.x).0
    }

    pub(super) fn count_click(&mut self, position: Point) -> u32 {
        let (last, at, count) = self.clicks;
        let again = self.now - last < self.click_seconds() && (position - at).length() < CLICK_DISTANCE;
        let count = if again { count + 1 } else { 1 };
        self.clicks = (self.now, position, count);
        count
    }

    pub(super) fn mark_press(&mut self, index: usize, position: Point) -> bool {
        if self.press_together(index, position) {
            return true;
        }
        let Some(view) = self.text_view(index) else { return false };
        let id = self.layout.nodes[index].id;
        let count = self.count_click(position);
        let under = self.mark_under(index, &view, position);
        let span = if count == 1 { Span::at(under) } else { Self::word_or_all(&view.shown.text, under, count) };
        self.picked = (count > 1).then_some((span.anchor, span.caret));
        let same = self.marked.take().filter(|marked| marked.id == id && self.modifiers.alt);
        let before = same.map(|marked| marked.spans()).unwrap_or_default();
        // The second press of two replaces what the first one added.
        let others = before.into_iter().skip(usize::from(count > 1));
        let mut marked = Marked::new(id, span.anchor, span.caret);
        marked.place([span].into_iter().chain(others).collect());
        self.whole_words = false;
        self.marked = Some(marked);
        self.undrawn = true;
        true
    }

    pub(super) fn mark_drag(&mut self, index: usize, position: Point) {
        let Some(view) = self.text_view(index) else { return };
        let under = self.mark_under(index, &view, position);
        let id = self.layout.nodes[index].id;
        let picked = self.picked;
        if let Some(marked) = self.marked.as_mut().filter(|marked| marked.id == id) {
            let (anchor, caret) = match picked {
                Some(picked) => words_to(&view.shown.text, picked, under),
                None => (marked.anchor, under),
            };
            let mut spans = marked.spans();
            spans[0] = Span::new(anchor, caret);
            marked.place(spans);
            self.undrawn = true;
        }
    }

    pub(super) fn mark(&mut self, id: NodeId, anchor: usize, caret: usize) {
        if self.mark_in_group(id, anchor, caret, false) {
            return;
        }
        self.whole_words = false;
        self.marked = Some(Marked::new(id, anchor, caret));
        self.undrawn = true;
    }

    /// Where a text is selected.
    pub(super) fn marking(&self, index: usize) -> Vec<Rect> {
        let Some(marked) = &self.marked else { return Vec::new() };
        let spans = match self.span_together(index) {
            Some((start, end)) => vec![Span::new(start, end)],
            None if marked.together.is_none() && marked.id == self.layout.nodes[index].id => marked.spans(),
            None => return Vec::new(),
        };
        let Some(view) = self.text_view(index) else { return Vec::new() };
        spans.iter().flat_map(|span| view.spans(span.start(), span.end())).collect()
    }

    /// What's selected outside a field, in text that's `selectable`.
    pub fn marked_text(&mut self) -> Option<String> {
        self.refresh();
        if self.is_together() {
            return self.text_together();
        }
        let marked = self.marked.as_ref()?;
        let node = self.layout.get(marked.id)?;
        let text = node.text()?;
        let mut spans = marked.spans();
        spans.sort_by_key(Span::start);
        let pieces: Option<Vec<&str>> = spans.iter().map(|span| text.get(span.start()..span.end())).collect();
        Some(pieces?.into_iter().filter(|piece| !piece.is_empty()).collect::<Vec<&str>>().join("\n").replace(HOLE, ""))
    }

    pub(super) fn copy_marked(&mut self, pressed: &Shortcut) -> Option<Response<M>> {
        self.marked.as_ref()?;
        let copies =
            |command| matches!(command, TextCommand::Copy | TextCommand::SelectNext | TextCommand::SelectMatches);
        let group = self.is_together();
        let command = self.own_command(pressed, |command| {
            copies(command) || (group && command == TextCommand::SelectAll && self.focused_input().is_none())
        })?;
        if group {
            match command {
                TextCommand::Copy if self.has_marked() && !self.keeps_from(command) => {
                    let text = self.marked_text()?;
                    self.platform.write_clipboard(&text);
                }
                TextCommand::SelectAll => self.mark_all_together(),
                _ => return None,
            }
            self.did = Some(command.name().into());
            return Some(Response::consumed());
        }
        let text = self.marked_text()?;
        let takes = !text.is_empty() || self.focused_input().is_none();
        if takes && self.keeps_from(command) {
            return None;
        }
        match command {
            TextCommand::Copy if !text.is_empty() => self.platform.write_clipboard(&text),
            TextCommand::SelectNext | TextCommand::SelectMatches
                if takes && self.mark_matches(command == TextCommand::SelectMatches) => {}
            _ => return None,
        }
        self.did = Some(command.name().into());
        Some(Response::consumed())
    }

    pub(super) fn follow_values(&mut self) {
        for (id, edit) in &mut self.edits {
            if let Some(Content::Input(content)) = self.layout.get(*id).map(|node| &node.content) {
                edit.follow(&content.text.text);
            }
        }
    }

    pub(super) fn forget_edits(&mut self) {
        let tree = &self.tree;
        self.edits.retain(|id, _| tree.holds(*id));
    }

    /// The text that's selected, in a field or out of one.
    pub fn selection(&mut self) -> Option<String> {
        self.refresh();
        let Some((index, content)) = self.focused_input() else { return self.marked_text() };
        let (caret, anchor) = self.ends(self.layout.nodes[index].id, &content.text.text);
        Some(content.text.text[caret.min(anchor)..caret.max(anchor)].to_owned())
    }

    pub fn typing(&mut self) -> Option<Typing> {
        self.refresh();
        let Some((index, content)) = self.menu_input().or_else(|| self.focused_input()) else {
            return self.typing_entry();
        };
        let node = &self.layout.nodes[index];
        let (caret, anchor) = self.ends(node.id, &content.text.text);
        Some(Typing {
            id: node.id,
            text: content.text.text.to_string(),
            anchor,
            caret,
            multiline: content.multiline,
            masked: content.masked,
            verbatim: content.verbatim || content.masked || content.keyboard != Keyboard::Words,
            keyboard: content.keyboard,
            several: self.has_several(index, &content),
            area: self.shown_rect(index),
        })
    }

    /// Moves the caret of the focused field as a finger moves over the keyboard of a phone, by how far it went since last
    /// told. `None` is that it was lifted.
    pub fn slide_caret(&mut self, by: Option<Point>) -> Response<M> {
        let Some(by) = by else {
            self.slid = None;
            return Response::consumed();
        };
        self.refresh();
        let Some((index, content)) = self.focused_input() else { return self.slide_in_entry(by) };
        let id = self.layout.nodes[index].id;
        let view = self.view(index, &content);
        let (caret, _) = self.ends(id, &content.text.text);
        let (Some(first), Some(last)) = (view.lines.first(), view.lines.last()) else { return Response::ignored() };
        let middle = |line: &TextLine| line.top + line.height * 0.5;
        let from = self.slid.unwrap_or_else(|| {
            let (line, along) = view.place(content.shown_index(caret));
            Point::new(along, middle(&view.lines[line]))
        });
        // Past the text it goes nowhere, so that it comes back as soon as the finger does.
        let left = view.lines.iter().map(TextLine::left).fold(f32::INFINITY, f32::min);
        let right = view.lines.iter().map(TextLine::right).fold(left, f32::max);
        let to = Point::new((from.x + by.x).clamp(left, right), (from.y + by.y).clamp(middle(first), middle(last)));
        self.slid = Some(to);
        let (under, _) = view.nearest(view.line_at(to.y), to.x);
        self.place_caret(id, under, under);
        self.reveals_caret = true;
        let mut response = Response::consumed();
        self.report(&mut response.messages);
        response
    }

    /// Replaces the bytes of the focused field from `start` to `end`, and selects from `anchor` to `caret` in the
    /// result.
    pub fn type_over(&mut self, start: usize, end: usize, with: &str, anchor: usize, caret: usize) -> Response<M> {
        self.refresh();
        let Some((index, content)) = self.focused_input() else {
            let mut response = self.replace_in_entry(start..end, with, anchor, caret);
            self.report(&mut response.messages);
            return response;
        };
        let text = &content.text.text;
        if text.get(start..end).is_none() {
            return Response::ignored();
        }
        let at_caret = start == end && !with.is_empty() && self.spans_at(index, &content) == [Span::at(start)];
        let at_cursor = start == end
            || self.spans_at(index, &content).first().map(|span| (span.start(), span.end())) == Some((start, end));
        let seen =
            Some(with).filter(|with| at_cursor && *with != "\n").and_then(|with| self.presses(with).into_iter().next());
        let coded = content.code.is_some() && at_caret && matches!(with, "\n" | "}" | ")" | "]");
        if coded || (at_cursor && self.asked(index, &content, with).is_some()) {
            let mut response = self.seeing(seen, |ui| {
                let typed = if with == "\n" { ui.edit_key(Key::Enter) } else { ui.edit_typed(with) };
                typed.unwrap_or_else(Response::consumed)
            });
            self.report(&mut response.messages);
            return response;
        }
        let mut response = self.seeing(seen, |ui| ui.replace_typed(index, &content, start, end, with, (anchor, caret)));
        self.report(&mut response.messages);
        response
    }

    fn replace_typed(
        &mut self,
        index: usize,
        content: &InputContent,
        start: usize,
        end: usize,
        with: &str,
        (anchor, caret): (usize, usize),
    ) -> Response<M> {
        let id = self.layout.nodes[index].id;
        let text = &content.text.text;
        let kept: String = with.chars().filter(|letter| keeps(*letter, content.multiline)).collect();
        let mut response = Response::consumed();
        let several = self.has_several(index, content);
        let changed = format!("{}{kept}{}", &text[..start], &text[end..]);
        if several
            && anchor == caret
            && changed != **text
            && let Some(works) = self.typed_everywhere(index, content, &changed, caret)
        {
            return self.change_all(works);
        }
        let edits = start != end || !kept.is_empty();
        if edits {
            response = self.replace(index, content, start, end, &kept);
        }
        if kept == with && self.edits.get(&id).is_none_or(|edit| (edit.anchor, edit.caret) != (anchor, caret)) {
            if edits {
                self.place_edited(id, vec![Span::new(anchor, caret)]);
            } else {
                self.place_caret(id, caret, anchor);
            }
        }
        response
    }

    /// Where typing goes, for raising a keyboard on screen. None if it goes nowhere.
    pub fn text_input_area(&mut self) -> Option<Rect> {
        self.refresh();
        let index = self.focused_input().map(|(index, _)| index).or(self.focused_entry())?;
        Some(self.shown_at(index, self.layout.nodes[index].rect))
    }

    /// Where the caret is, for the system to put an input method's window beside.
    pub fn caret_area(&mut self) -> Option<Rect> {
        self.refresh();
        if let Some(index) = self.focused_entry() {
            let node = &self.layout.nodes[index];
            let area = node.entry.as_ref()?.caret_area.translate(Point::new(node.rect.x, node.rect.y));
            return Some(self.shown_at(index, area));
        }
        let (index, _) = self.focused_input()?;
        let (editing, inner) = (self.editing()?, self.layout.nodes[index].content_rect());
        let caret = editing.caret;
        let area = Rect::new(inner.x + caret.x, inner.y + caret.y, 1.0, caret.height);
        Some(self.shown_at(index, area.translate(Point::ZERO - editing.scroll)))
    }

    pub fn cursor(&mut self) -> Cursor {
        self.refresh();
        if self.lifted.is_some() {
            return Cursor::Grabbing;
        }
        let held = self.presses.iter().find_map(|press| press.target);
        let Some(node) = held.or(self.hover).and_then(|id| self.layout.get(id)) else { return Cursor::Default };
        let editable = matches!(node.content, Content::Input(_)) || node.selectable || node.entry.is_some();
        node.cursor.unwrap_or(if editable { Cursor::Text } else { Cursor::Default })
    }
}
