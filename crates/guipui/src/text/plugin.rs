//! Adding marks, commands and ways of typing to a field.

use std::ops::Range;
use std::sync::Arc;

use crate::event::Shortcut;
use crate::paint::Color;

/// What a plugin is shown: the text and what's selected in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Writing<'text> {
    pub text: &'text str,
    /// An anchor and a caret for each cursor, the main one first. They're in bytes, as everything here is.
    pub cursors: Vec<(usize, usize)>,
}

impl<'text> Writing<'text> {
    pub fn selected(&self) -> Range<usize> {
        let (anchor, caret) = self.cursors.first().copied().unwrap_or_default();
        anchor.min(caret)..anchor.max(caret)
    }

    pub fn selected_text(&self) -> &'text str {
        self.text.get(self.selected()).unwrap_or_default()
    }

    pub fn selected_lines(&self) -> Range<usize> {
        let selected = self.selected();
        let start = self.text[..selected.start].rfind('\n').map_or(0, |end| end + 1);
        let last = if selected.end > start && self.text[..selected.end].ends_with('\n') {
            selected.end - 1
        } else {
            selected.end
        };
        start..self.text[last..].find('\n').map_or(self.text.len(), |end| last + end)
    }
}

/// A colour behind part of the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub bytes: Range<usize>,
    pub color: Color,
}

/// Changes to a text, and where they leave the cursors. A plugin asks for these, and `on_edit` tells of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edits {
    /// The bytes replaced, counted in the text as it was, and what's there instead.
    pub replace: Vec<(Range<usize>, String)>,
    /// An anchor and a caret for each cursor, in the text as it will be. None keeps them where they are.
    pub cursors: Option<Vec<(usize, usize)>>,
}

impl Edits {
    pub fn replace(bytes: Range<usize>, with: impl Into<String>) -> Edits {
        Edits { replace: vec![(bytes, with.into())], cursors: None }
    }

    /// Where a place in the text as it was has gone, as for a bookmark or a comment. One where something is typed goes
    /// after it, and one in what's taken out goes to the end of what replaced it.
    pub fn carried(&self, at: usize) -> usize {
        let before = self.replace.iter().filter(|(part, _)| part.start <= at);
        let (added, gone) = before
            .fold((0, 0), |(added, gone), (part, with)| (added + with.len(), gone + part.end.min(at) - part.start));
        at + added - gone
    }

    pub fn cursors(mut self, cursors: impl Into<Vec<(usize, usize)>>) -> Edits {
        self.cursors = Some(cursors.into());
        self
    }
}

type Marks = Arc<dyn Fn(&Writing) -> Vec<Mark> + Send + Sync>;
type Typing = Arc<dyn Fn(&Writing, &str) -> Option<Edits> + Send + Sync>;

#[derive(Clone)]
pub struct PluginCommand {
    pub name: Arc<str>,
    pub title: Arc<str>,
    pub shortcut: Option<Shortcut>,
    pub(crate) run: Arc<dyn Fn(&Writing) -> Edits + Send + Sync>,
}

#[derive(Clone)]
pub struct Plugin {
    pub name: Arc<str>,
    pub commands: Vec<PluginCommand>,
    pub(crate) marks: Option<Marks>,
    pub(crate) typing: Option<Typing>,
}

impl PartialEq for Plugin {
    fn eq(&self, other: &Plugin) -> bool {
        let same_marks = match (&self.marks, &other.marks) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (one, other) => one.is_none() && other.is_none(),
        };
        let same_typing = match (&self.typing, &other.typing) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (one, other) => one.is_none() && other.is_none(),
        };
        let mut commands = self.commands.iter().zip(&other.commands);
        self.name == other.name
            && same_marks
            && same_typing
            && self.commands.len() == other.commands.len()
            && commands.all(|(one, other)| Arc::ptr_eq(&one.run, &other.run))
    }
}

impl Plugin {
    pub fn new(name: impl Into<Arc<str>>) -> Plugin {
        Plugin { name: name.into(), commands: Vec::new(), marks: None, typing: None }
    }

    /// Called each time the text is drawn, so it should be quick.
    pub fn marks(mut self, marks: impl Fn(&Writing) -> Vec<Mark> + Send + Sync + 'static) -> Plugin {
        self.marks = Some(Arc::new(marks));
        self
    }

    pub fn command(
        mut self,
        name: impl Into<Arc<str>>,
        title: impl Into<Arc<str>>,
        shortcut: impl Into<Option<Shortcut>>,
        run: impl Fn(&Writing) -> Edits + Send + Sync + 'static,
    ) -> Plugin {
        let (name, title, shortcut) = (name.into(), title.into(), shortcut.into());
        self.commands.push(PluginCommand { name, title, shortcut, run: Arc::new(run) });
        self
    }

    /// Told what's about to be typed. None types it as usual.
    pub fn typing(mut self, typing: impl Fn(&Writing, &str) -> Option<Edits> + Send + Sync + 'static) -> Plugin {
        self.typing = Some(Arc::new(typing));
        self
    }

    /// Marks everything that's the same as what's selected.
    pub fn matches(color: Color) -> Plugin {
        Plugin::new("matches").marks(move |writing| {
            let (selected, wanted) = (writing.selected(), writing.selected_text());
            if wanted.trim().is_empty() || wanted.contains('\n') {
                return Vec::new();
            }
            let found = writing.text.match_indices(wanted).map(|(start, found)| start..start + found.len());
            found.filter(|bytes| *bytes != selected).map(|bytes| Mark { bytes, color }).collect()
        })
    }

    /// Marks the bracket beside the cursor and its other half.
    pub fn brackets(color: Color) -> Plugin {
        Plugin::new("brackets").marks(move |writing| {
            let Some((anchor, caret)) = writing.cursors.first() else { return Vec::new() };
            let pair = if anchor == caret { paired(writing.text, *caret) } else { None };
            pair.into_iter().flatten().map(|at| Mark { bytes: at..at + 1, color }).collect()
        })
    }

    /// Types the other half of a bracket or quote.
    pub fn close_pairs() -> Plugin {
        Plugin::new("close_pairs").typing(|writing, typed| {
            let [(anchor, caret)] = writing.cursors[..] else { return None };
            let after = writing.text[caret..].chars().next();
            if anchor == caret && matches!(typed, ")" | "]" | "}" | "\"") && after == typed.chars().next() {
                return Some(Edits::default().cursors([(caret + 1, caret + 1)]));
            }
            let close = match typed {
                "(" => ")",
                "[" => "]",
                "{" => "}",
                "\"" => "\"",
                _ => return None,
            };
            let selected = writing.selected();
            let before = writing.text[..caret].chars().next_back();
            let in_word = |letter: Option<char>| letter.is_some_and(|letter| letter.is_alphanumeric() || letter == '_');
            if selected.is_empty() && (in_word(after) || (typed == "\"" && in_word(before))) {
                return None;
            }
            let round = format!("{typed}{}{close}", writing.selected_text());
            Some(Edits::replace(selected, round).cursors([(anchor + 1, caret + 1)]))
        })
    }
}

fn paired(text: &str, caret: usize) -> Option<[usize; 2]> {
    let bytes = text.as_bytes();
    let half = |at: usize| match bytes.get(at)? {
        b'(' => Some((b')', true)),
        b'[' => Some((b']', true)),
        b'{' => Some((b'}', true)),
        b')' => Some((b'(', false)),
        b']' => Some((b'[', false)),
        b'}' => Some((b'{', false)),
        _ => None,
    };
    let beside = [Some(caret), caret.checked_sub(1)].into_iter().flatten();
    let (at, (other, forward)) = beside.filter_map(|at| Some((at, half(at)?))).next()?;
    let own = bytes[at];
    let mut depth = 0;
    let mut found = |place: &usize| {
        if bytes[*place] == own {
            depth += 1;
        } else if bytes[*place] == other {
            depth -= 1;
        }
        depth == 0
    };
    let end = if forward { (at..bytes.len()).find(&mut found) } else { (0..=at).rev().find(&mut found) }?;
    Some([at, end])
}
