//! Measuring, styling and editing text.

#[cfg(target_vendor = "apple")]
mod apple;
pub mod commands;
pub(crate) mod copied;
pub mod fonts;
pub mod line;
pub mod menu;
#[cfg(any(target_os = "ios", target_os = "android"))]
mod phone;
pub mod plugin;
pub(crate) mod recent;
pub mod rich;
pub mod words;

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use crate::element::{TextContent, Truncate};
use crate::geometry::{Rect, Size};
use crate::text::fonts::Fonts;
use crate::text::line::{Letter, TextLine};

#[derive(Clone, Debug, PartialEq)]
pub struct TextLayout {
    /// Where `area` shows in the window. It's another size in what's zoomed.
    pub shown: Rect,
    pub text: String,
    pub lines: Arc<[TextLine]>,
    pub area: Rect,
    pub anchor: usize,
    pub caret: usize,
}

pub trait TextMeasure: Send + Sync {
    /// The room it's given when it's shown, which is a whole number of pixels wide. `width` isn't rounded.
    fn measure(&self, content: &TextContent, max_width: f32) -> Size;

    /// How wide its widest line is if nothing wraps, as for how far apart the letters of a font of even width are.
    fn width(&self, content: &TextContent) -> f32 {
        self.lines(content, f32::INFINITY).iter().map(TextLine::right).fold(0.0, f32::max)
    }

    /// There's always at least one, even with no text.
    fn lines(&self, content: &TextContent, max_width: f32) -> Arc<[TextLine]>;

    fn fonts(&self) -> Option<&Fonts> {
        None
    }

    fn set_hinting(&self, hinting: bool) {
        let _ = hinting;
    }

    /// Another number each time the same text may come out another size, as once a font is loaded.
    fn revision(&self) -> u64 {
        0
    }
}

/// Every letter is half as wide as it's tall, so a test needn't have fonts.
pub struct FixedMeasure;

pub const FIXED_ADVANCE: f32 = 0.5;
/// From one line to the next as `FixedMeasure` has it, which only tests use. With fonts it's `text::fonts::LINE_SPACING`.
pub const LINE_HEIGHT: f32 = 1.25;

/// What ends a line: these, alone or as a carriage return and line feed together.
pub(crate) fn breaks_line(letter: char) -> bool {
    matches!(letter, '\n' | '\r' | '\u{1C}'..='\u{1E}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Each line of `text` as it was written, before it's wrapped, without what ended it.
pub(crate) fn paragraphs(text: &str) -> Vec<Range<usize>> {
    let (mut found, mut start) = (Vec::new(), 0);
    for (at, ending) in text.match_indices(breaks_line) {
        if ending == "\n" && at == start && text[..at].ends_with('\r') {
            start = at + 1;
            continue;
        }
        found.push(start..at);
        start = at + ending.len();
    }
    found.push(start..text.len());
    found
}

/// The same with every line ended by a line feed alone. `follows` is what comes after it.
pub(crate) fn plain_breaks<'text>(text: &'text str, follows: &str) -> Cow<'text, str> {
    if !text.contains(|letter| letter != '\n' && breaks_line(letter)) {
        return Cow::Borrowed(text);
    }
    let lines = text.replace("\r\n", "\n");
    let lines = if follows.starts_with('\n') { lines.strip_suffix('\r').unwrap_or(&lines) } else { &lines };
    Cow::Owned(lines.replace(breaks_line, "\n"))
}

struct FixedLine {
    start: usize,
    end: usize,
    width: f32,
    ends_paragraph: bool,
}

fn fixed_letter(content: &TextContent, at: usize) -> Size {
    let style = content.spans.as_ref().and_then(|spans| spans.at(at));
    let size = style.and_then(|style| style.size).unwrap_or(content.size);
    style.and_then(|style| style.room).unwrap_or(Size::new(size * FIXED_ADVANCE, size))
}

fn fixed_width(content: &TextContent, start: usize, end: usize) -> f32 {
    if content.spans.is_none() {
        return content.text[start..end].chars().count() as f32 * content.size * FIXED_ADVANCE;
    }
    content.text[start..end].char_indices().map(|(at, _)| fixed_letter(content, start + at).width).sum()
}

fn fixed_height(content: &TextContent, line: &FixedLine) -> f32 {
    if content.spans.is_none() || line.start == line.end {
        return content.size;
    }
    let letters = content.text[line.start..line.end].char_indices();
    letters.map(|(at, _)| fixed_letter(content, line.start + at).height).fold(0.0, f32::max)
}

/// How far below a line the next one starts.
fn fixed_gap(content: &TextContent, line: &FixedLine) -> f32 {
    let between = content.line_height.map_or(0.0, |height| (height - LINE_HEIGHT) * fixed_height(content, line));
    between + if line.ends_paragraph { content.paragraph_space } else { 0.0 }
}

fn fixed_lines(content: &TextContent, max_width: f32) -> Vec<FixedLine> {
    let mut lines = Vec::new();
    for Range { start: paragraph_start, end } in paragraphs(&content.text) {
        let paragraph = &content.text[paragraph_start..end];
        let (mut line_start, mut line_end, mut at) = (paragraph_start, paragraph_start, paragraph_start);
        for (place, word) in paragraph.split(' ').enumerate() {
            let word_start = if place == 0 { at } else { at + 1 };
            let word_end = word_start + word.len();
            let wraps = content.truncate == Truncate::None
                && line_end > line_start
                && fixed_width(content, line_start, word_end) > max_width;
            if wraps {
                let width = fixed_width(content, line_start, line_end);
                lines.push(FixedLine { start: line_start, end: word_start, width, ends_paragraph: false });
                line_start = word_start;
            }
            (line_end, at) = (word_end, word_end);
        }
        let width = fixed_width(content, line_start, line_end);
        lines.push(FixedLine { start: line_start, end: line_end, width, ends_paragraph: true });
    }
    lines
}

impl TextMeasure for FixedMeasure {
    fn lines(&self, content: &TextContent, max_width: f32) -> Arc<[TextLine]> {
        let mut top = 0.0;
        let line = |line: &FixedLine| {
            let (mut left, height) = (0.0, fixed_height(content, line));
            let within = &content.text[line.start..line.end];
            let letter = |(at, letter): (usize, char)| {
                let start = line.start + at;
                let size = fixed_letter(content, start);
                left += size.width;
                let part = start..start + letter.len_utf8();
                Letter {
                    part,
                    left: left - size.width,
                    width: size.width,
                    size: size.height * LINE_HEIGHT,
                    leftward: false,
                }
            };
            let letters = within.char_indices().map(letter).collect();
            let (above, part) = (top, line.start..line.end);
            top += height * LINE_HEIGHT + fixed_gap(content, line);
            let height = height * LINE_HEIGHT;
            TextLine {
                part,
                top: above,
                height,
                baseline: above + height * 0.8,
                letters,
                leftward: false,
                empty_at: 0.0,
            }
        };
        fixed_lines(content, max_width).iter().map(line).collect()
    }

    fn measure(&self, content: &TextContent, max_width: f32) -> Size {
        if content.truncate != Truncate::None {
            let whole = fixed_width(content, 0, content.text.len());
            return Size::new(whole.min(max_width), content.size * LINE_HEIGHT);
        }
        let lines = fixed_lines(content, max_width);
        let widest = lines.iter().map(|line| line.width).fold(0.0, f32::max);
        let gaps = lines[1..].iter().zip(&lines).map(|(_, above)| fixed_gap(content, above));
        let tall = lines.iter().map(|line| fixed_height(content, line)).sum::<f32>() * LINE_HEIGHT;
        Size::new(widest, tall + gaps.sum::<f32>())
    }
}
