//! Text that isn't all alike: some of it bold, larger, coloured, a link, or an element among the words.

use std::collections::BTreeSet;
use std::ops::{Deref, Range};
use std::sync::Arc;

use crate::geometry::Size;
use crate::paint::Color;
use crate::style::Number;

/// Stands in the text for an element that sits among the words.
pub const HOLE: char = '\u{FFFC}';

pub const BOLD: u16 = 700;

/// How part of some text differs from the rest. Whatever is None is as it is around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    pub color: Option<Color>,
    pub highlight: Option<Color>,
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub size: Option<f32>,
    pub font: Option<Arc<str>>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    /// What `on_link` is told when it's pressed.
    pub link: Option<Arc<str>>,
    pub(crate) room: Option<Size>,
}

impl TextStyle {
    pub fn new() -> TextStyle {
        TextStyle::default()
    }

    pub fn color(mut self, color: Color) -> TextStyle {
        self.color = Some(color);
        self
    }

    pub fn highlight(mut self, color: Color) -> TextStyle {
        self.highlight = Some(color);
        self
    }

    pub fn weight(mut self, weight: u16) -> TextStyle {
        self.weight = Some(weight);
        self
    }

    pub fn bold(self) -> TextStyle {
        self.weight(BOLD)
    }

    pub fn italic(mut self) -> TextStyle {
        self.italic = Some(true);
        self
    }

    pub fn size(mut self, size: impl Number) -> TextStyle {
        self.size = Some(size.to_f32());
        self
    }

    pub fn font(mut self, family: impl Into<Arc<str>>) -> TextStyle {
        self.font = Some(family.into());
        self
    }

    pub fn underline(mut self) -> TextStyle {
        self.underline = Some(true);
        self
    }

    pub fn strike(mut self) -> TextStyle {
        self.strike = Some(true);
        self
    }

    pub fn link(mut self, to: impl Into<Arc<str>>) -> TextStyle {
        self.link = Some(to.into());
        self
    }

    /// This, and what `under` has where this says nothing.
    pub fn over(&self, under: &TextStyle) -> TextStyle {
        TextStyle {
            color: self.color.or(under.color),
            highlight: self.highlight.or(under.highlight),
            weight: self.weight.or(under.weight),
            italic: self.italic.or(under.italic),
            size: self.size.or(under.size),
            font: self.font.clone().or_else(|| under.font.clone()),
            underline: self.underline.or(under.underline),
            strike: self.strike.or(under.strike),
            link: self.link.clone().or_else(|| under.link.clone()),
            room: self.room.or(under.room),
        }
    }

    /// What this and `other` agree on.
    pub fn common(&self, other: &TextStyle) -> TextStyle {
        fn same<T: PartialEq + Clone>(one: &Option<T>, other: &Option<T>) -> Option<T> {
            one.clone().filter(|_| one == other)
        }
        TextStyle {
            color: same(&self.color, &other.color),
            highlight: same(&self.highlight, &other.highlight),
            weight: same(&self.weight, &other.weight),
            italic: same(&self.italic, &other.italic),
            size: same(&self.size, &other.size),
            font: same(&self.font, &other.font),
            underline: same(&self.underline, &other.underline),
            strike: same(&self.strike, &other.strike),
            link: same(&self.link, &other.link),
            room: None,
        }
    }

    fn without(&self, gone: &TextStyle) -> TextStyle {
        fn left<T: Clone, Gone>(own: &Option<T>, gone: &Option<Gone>) -> Option<T> {
            own.clone().filter(|_| gone.is_none())
        }
        TextStyle {
            color: left(&self.color, &gone.color),
            highlight: left(&self.highlight, &gone.highlight),
            weight: left(&self.weight, &gone.weight),
            italic: left(&self.italic, &gone.italic),
            size: left(&self.size, &gone.size),
            font: left(&self.font, &gone.font),
            underline: left(&self.underline, &gone.underline),
            strike: left(&self.strike, &gone.strike),
            link: left(&self.link, &gone.link),
            room: self.room,
        }
    }

    fn is_plain(&self) -> bool {
        *self == TextStyle::default()
    }
}

/// A change to how text looks, for `restyle` or an action: `button.on_press(Restyle::Toggle(TextStyle::new().bold()))`
/// does it to whatever is selected in the field being typed in. With nothing selected, what's typed next has it. The
/// button needs `.focusable(false)` too, so as not to take the focus from the field.
#[derive(Clone, Debug, PartialEq)]
pub enum Restyle {
    /// Has it look so, or takes that away if all of it already does.
    Toggle(TextStyle),
    Set(TextStyle),
    /// Takes away whatever this mentions, however it's set.
    Unset(TextStyle),
    Clear,
}

impl Restyle {
    fn settled(&self, now: &TextStyle) -> Restyle {
        match self {
            Restyle::Toggle(style) if style.common(now) == *style => Restyle::Unset(style.clone()),
            Restyle::Toggle(style) => Restyle::Set(style.clone()),
            other => other.clone(),
        }
    }

    pub(crate) fn change(&self, style: &mut TextStyle) {
        match self {
            Restyle::Toggle(wanted) | Restyle::Set(wanted) => *style = wanted.over(style),
            Restyle::Unset(gone) => *style = style.without(gone),
            Restyle::Clear => *style = TextStyle::default(),
        }
    }

    pub(crate) fn next(&self, now: &TextStyle) -> TextStyle {
        let mut style = now.clone();
        self.settled(now).change(&mut style);
        style
    }
}

/// Where the main cursor of a field is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selected {
    pub anchor: usize,
    pub caret: usize,
    /// How what's typed next will look, once something has been picked for it.
    pub next: Option<TextStyle>,
}

impl Selected {
    pub fn part(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// What's true of all that's selected, for showing which buttons are on.
    pub fn style(&self, words: &RichText) -> TextStyle {
        self.next.clone().unwrap_or_else(|| words.style_of(self.part()))
    }
}

/// The bytes from `part.start` to `part.end`, and how they look.
#[derive(Clone, Debug, PartialEq)]
pub struct TextSpan {
    pub part: Range<usize>,
    pub style: TextStyle,
}

impl TextSpan {
    pub fn new(part: Range<usize>, style: TextStyle) -> TextSpan {
        TextSpan { part, style }
    }
}

/// What changes the letters themselves, and so has them measured afresh. Colours don't.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Shaping {
    pub part: Range<usize>,
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub font: Option<Arc<str>>,
    size: Option<u32>,
    room: Option<(u32, u32)>,
}

impl Shaping {
    fn of(span: &TextSpan) -> Option<Shaping> {
        let TextStyle { weight, italic, size, font, room, .. } = &span.style;
        let shapes = weight.is_some() || italic.is_some() || size.is_some() || font.is_some() || room.is_some();
        shapes.then(|| Shaping {
            part: span.part.clone(),
            weight: *weight,
            italic: *italic,
            font: font.clone(),
            size: size.map(f32::to_bits),
            room: room.map(|room| (room.width.to_bits(), room.height.to_bits())),
        })
    }

    pub fn size(&self) -> Option<f32> {
        self.size.map(f32::from_bits)
    }

    /// The same, counted from the start of `part` and no longer than it.
    pub fn within(&self, part: &Range<usize>) -> Shaping {
        let own = |at: usize| at.clamp(part.start, part.end) - part.start;
        Shaping { part: own(self.part.start)..own(self.part.end), ..self.clone() }
    }

    pub fn room(&self) -> Option<Size> {
        self.room.map(|(width, height)| Size::new(f32::from_bits(width), f32::from_bits(height)))
    }
}

/// Spans in order, none over another.
#[derive(Clone, Debug)]
pub struct Spans {
    parts: Arc<[TextSpan]>,
    shaping: Option<Arc<[Shaping]>>,
}

impl PartialEq for Spans {
    fn eq(&self, other: &Spans) -> bool {
        Arc::ptr_eq(&self.parts, &other.parts) || self.parts == other.parts
    }
}

impl Deref for Spans {
    type Target = [TextSpan];

    fn deref(&self) -> &[TextSpan] {
        &self.parts
    }
}

impl<List: Into<Vec<TextSpan>>> From<List> for Spans {
    fn from(spans: List) -> Spans {
        let parts = apart(spans.into());
        let shaping: Vec<Shaping> = parts.iter().filter_map(Shaping::of).collect();
        Spans { parts: parts.into(), shaping: (!shaping.is_empty()).then(|| shaping.into()) }
    }
}

impl Spans {
    pub fn at(&self, index: usize) -> Option<&TextStyle> {
        let after = self.parts.partition_point(|span| span.part.end <= index);
        self.parts.get(after).filter(|span| span.part.contains(&index)).map(|span| &span.style)
    }

    /// Those with any of `part` in them.
    pub(crate) fn within(&self, part: &Range<usize>) -> &[TextSpan] {
        let first = self.parts.partition_point(|span| span.part.end <= part.start);
        let last = self.parts.partition_point(|span| span.part.start < part.end);
        &self.parts[first..last.max(first)]
    }

    /// Whether anything is drawn with the letters, behind, under or through them.
    pub(crate) fn marked(&self) -> bool {
        let marks = |style: &TextStyle| {
            style.highlight.is_some() || style.underline == Some(true) || style.strike == Some(true)
        };
        self.parts.iter().any(|span| marks(&span.style))
    }

    /// The same letters all in one colour, for a shadow of them.
    pub(crate) fn in_shadow(&self) -> Spans {
        let plain = |span: &TextSpan| {
            let style = TextStyle { color: None, highlight: None, ..span.style.clone() };
            TextSpan::new(span.part.clone(), style)
        };
        Spans::from(self.parts.iter().map(plain).collect::<Vec<TextSpan>>())
    }

    /// Gives each element among the words the room it needs, in order.
    pub(crate) fn with_rooms(&self, rooms: &[Size]) -> Spans {
        let mut rooms = rooms.iter();
        let mut parts = self.parts.to_vec();
        for span in parts.iter_mut().filter(|span| span.style.room.is_some()) {
            span.style.room = Some(rooms.next().copied().unwrap_or(Size::ZERO));
        }
        Spans::from(parts)
    }

    pub(crate) fn rooms(&self) -> impl Iterator<Item = usize> {
        self.parts.iter().filter(|span| span.style.room.is_some()).map(|span| span.part.start)
    }

    /// Each link, whole even where only some of it is bold.
    pub(crate) fn links(&self) -> Vec<(Range<usize>, Arc<str>)> {
        let mut links: Vec<(Range<usize>, Arc<str>)> = Vec::new();
        for TextSpan { part, style } in self.parts.iter() {
            let Some(link) = &style.link else { continue };
            match links.last_mut().filter(|(last, to)| last.end == part.start && to == link) {
                Some((last, _)) => last.end = part.end,
                None => links.push((part.clone(), link.clone())),
            }
        }
        links
    }

    pub(crate) fn shaping(&self) -> Option<&Arc<[Shaping]>> {
        self.shaping.as_ref()
    }

    /// As they are once `with` bytes are where `gone` was.
    pub(crate) fn moved(&self, gone: &Range<usize>, with: usize) -> Spans {
        Spans::from(moved(&self.parts, gone, with))
    }
}

/// Where spans cover the same letters, the later has the last word.
fn apart(mut spans: Vec<TextSpan>) -> Vec<TextSpan> {
    spans.retain(|span| span.part.start < span.part.end && !span.style.is_plain());
    if spans.windows(2).all(|pair| pair[0].part.end <= pair[1].part.start) {
        return joined(spans);
    }
    let mut edges: Vec<(usize, bool, usize)> = Vec::with_capacity(spans.len() * 2);
    for (place, span) in spans.iter().enumerate() {
        edges.push((span.part.start, true, place));
        edges.push((span.part.end, false, place));
    }
    edges.sort_unstable();
    let (mut over, mut from, mut done) = (BTreeSet::new(), 0, Vec::new());
    for (at, opens, place) in edges {
        if at > from && !over.is_empty() {
            let style = over.iter().fold(TextStyle::default(), |under, place: &usize| spans[*place].style.over(&under));
            done.push(TextSpan::new(from..at, style));
        }
        from = at;
        if opens {
            over.insert(place);
        } else {
            over.remove(&place);
        }
    }
    joined(done)
}

fn joined(spans: Vec<TextSpan>) -> Vec<TextSpan> {
    let mut kept: Vec<TextSpan> = Vec::with_capacity(spans.len());
    for span in spans {
        match kept.last_mut() {
            Some(last) if last.part.end == span.part.start && last.style == span.style && last.style.room.is_none() => {
                last.part.end = span.part.end;
            }
            _ => kept.push(span),
        }
    }
    kept
}

/// What's put in is like what it follows, unless that's a link or an element, whose ends it only touches.
fn moved(spans: &[TextSpan], gone: &Range<usize>, with: usize) -> Vec<TextSpan> {
    let follows = |span: &TextSpan| span.style.link.is_none() && span.style.room.is_none();
    let start = |at: usize| match at {
        at if at < gone.start => at,
        at if at < gone.end => gone.start + with,
        at => at - gone.end + gone.start + with,
    };
    let moved = spans.iter().map(|span| {
        let end = match span.part.end {
            end if end < gone.start => end,
            end if end == gone.start => end + if follows(span) { with } else { 0 },
            end if end < gone.end => gone.start + with,
            end => end - gone.end + gone.start + with,
        };
        let from = match span.part.start == gone.start && gone.start < gone.end {
            true => gone.start,
            false => start(span.part.start),
        };
        TextSpan::new(from..end.max(from), span.style.clone())
    });
    moved.collect()
}

/// Text with its styles, for showing with `rich` and for editing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RichText {
    text: String,
    spans: Vec<TextSpan>,
}

impl<Words: Into<String>> From<Words> for RichText {
    fn from(text: Words) -> RichText {
        RichText { text: text.into(), spans: Vec::new() }
    }
}

impl RichText {
    pub fn new() -> RichText {
        RichText::default()
    }

    pub fn and(mut self, text: impl AsRef<str>) -> RichText {
        self.text.push_str(text.as_ref());
        self
    }

    pub fn styled(mut self, text: impl AsRef<str>, style: TextStyle) -> RichText {
        let start = self.text.len();
        self.text.push_str(text.as_ref());
        self.spans.push(TextSpan::new(start..self.text.len(), style));
        self
    }

    pub(crate) fn of(text: &str, spans: Option<&Spans>) -> RichText {
        RichText { text: text.to_owned(), spans: spans.map_or_else(Vec::new, |spans| spans.to_vec()) }
    }

    /// Does `change` to all of these at once. Toggling looks at every one of them.
    pub fn change(&mut self, parts: &[Range<usize>], change: &Restyle) {
        let looks = parts.iter().filter(|part| !part.is_empty()).map(|part| self.style_of(part.clone()));
        let Some(now) = looks.reduce(|one, other| one.common(&other)) else { return };
        let change = change.settled(&now);
        for part in parts {
            self.restyle(part.clone(), |style| change.change(style));
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn spans(&self) -> &[TextSpan] {
        &self.spans
    }

    /// Only `part` of it.
    pub fn slice(&self, part: Range<usize>) -> RichText {
        let part = self.within(part);
        let near = self.spans.iter().filter(|span| span.part.start < part.end && span.part.end > part.start);
        let own = |at: usize| at.clamp(part.start, part.end) - part.start;
        let spans = near.map(|span| TextSpan::new(own(span.part.start)..own(span.part.end), span.style.clone()));
        RichText { text: self.text[part.clone()].to_owned(), spans: spans.collect() }
    }

    fn within(&self, part: Range<usize>) -> Range<usize> {
        let whole = |at: usize| (0..=at.min(self.text.len())).rev().find(|at| self.text.is_char_boundary(*at));
        let start = whole(part.start).unwrap_or(0);
        start..whole(part.end).unwrap_or(0).max(start)
    }

    /// Puts `with` where `part` was. It looks like the letter before it.
    pub fn replace(&mut self, part: Range<usize>, with: &str) {
        let part = self.within(part);
        self.spans = apart(moved(&self.spans, &part, with.len()));
        self.text.replace_range(part, with);
    }

    /// Has what's from `start` on look as `like` does and nothing else.
    pub(crate) fn restyle_as(&mut self, start: usize, like: &RichText) {
        self.restyle(start..start + like.text.len(), |style| *style = TextStyle::default());
        let moved = |span: &TextSpan| TextSpan::new(start + span.part.start..start + span.part.end, span.style.clone());
        self.spans.extend(like.spans.iter().map(moved));
        self.spans = apart(std::mem::take(&mut self.spans));
    }

    /// Changes `part` to look like `style`, leaving what `style` doesn't mention.
    pub fn style(&mut self, part: Range<usize>, style: TextStyle) {
        self.spans.push(TextSpan::new(self.within(part), style));
        self.spans = apart(std::mem::take(&mut self.spans));
    }

    /// Changes how each stretch of `part` looks, as for taking a colour or a link away.
    pub fn restyle(&mut self, part: Range<usize>, change: impl Fn(&mut TextStyle)) {
        let part = self.within(part);
        let (mut kept, mut done) = (Vec::new(), part.start);
        let changed = |from: usize, to: usize, style: &TextStyle, kept: &mut Vec<TextSpan>| {
            let mut style = style.clone();
            change(&mut style);
            kept.push(TextSpan::new(from..to, style));
        };
        for span in apart(std::mem::take(&mut self.spans)) {
            let (from, to) = (span.part.start.max(part.start), span.part.end.min(part.end));
            if from >= to {
                kept.push(span);
                continue;
            }
            kept.push(TextSpan::new(span.part.start..from, span.style.clone()));
            changed(done, from, &TextStyle::default(), &mut kept);
            changed(from, to, &span.style, &mut kept);
            kept.push(TextSpan::new(to..span.part.end, span.style.clone()));
            done = to;
        }
        changed(done, part.end, &TextStyle::default(), &mut kept);
        kept.sort_by_key(|span| (span.part.start, span.part.end));
        self.spans = apart(kept);
    }

    /// What all of `part` has in common, as for showing which buttons are on. For no letters at all, how the next typed
    /// there would look.
    pub fn style_of(&self, part: Range<usize>) -> TextStyle {
        let part = self.within(part);
        let spans = apart(self.spans.clone());
        if part.is_empty() {
            let before = spans.iter().find(|span| span.part.start < part.start && part.start <= span.part.end);
            return before.map(|span| TextStyle { room: None, link: None, ..span.style.clone() }).unwrap_or_default();
        }
        let (mut done, mut common) = (part.start, None::<TextStyle>);
        let mut meet = |style: &TextStyle| {
            common = Some(common.take().map_or_else(|| style.clone(), |common| common.common(style)));
        };
        for span in spans.iter().filter(|span| span.part.start < part.end && span.part.end > part.start) {
            if span.part.start > done {
                meet(&TextStyle::default());
            }
            meet(&span.style);
            done = span.part.end;
        }
        if done < part.end {
            meet(&TextStyle::default());
        }
        common.unwrap_or_default()
    }
}
