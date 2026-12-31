use std::collections::BTreeSet;
use std::ops::Range;

use crate::element::{Code, InputContent};
use crate::event::Response;
use crate::text::commands::TextCommand;
use crate::ui::Ui;
use crate::ui::cursors::{Part, Span, Work, carried};

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |end| end + 1)
}

fn line_from(text: &str, start: usize) -> &str {
    text[start..].split('\n').next().unwrap_or_default()
}

fn lead(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn lines_touched(text: &str, spans: &[Span]) -> BTreeSet<usize> {
    let mut starts = BTreeSet::new();
    for span in spans {
        let mut at = line_start(text, span.start());
        starts.insert(at);
        while let Some(end) = text[at..].find('\n') {
            at += end + 1;
            if at >= span.end() {
                break;
            }
            starts.insert(at);
        }
    }
    starts
}

fn indented(text: &str, starts: &BTreeSet<usize>, code: &Code) -> Vec<Part> {
    let full = starts.iter().filter(|start| starts.len() == 1 || !line_from(text, **start).trim().is_empty());
    full.map(|start| Part { start: *start, end: *start, with: code.indent.to_string() }).collect()
}

fn outdented(text: &str, starts: &BTreeSet<usize>, code: &Code) -> Vec<Part> {
    let part = |start: &usize| {
        let lead = lead(line_from(text, *start));
        let spaces = lead.len() - lead.trim_start_matches(' ').len();
        let gone = if lead.starts_with('\t') { 1 } else { spaces.min(code.indent.len().max(1)) };
        Part { start: *start, end: start + gone, with: String::new() }
    };
    starts.iter().map(part).collect()
}

fn commented(text: &str, starts: &BTreeSet<usize>, sign: &str) -> Vec<Part> {
    let lines: Vec<(usize, &str)> = starts.iter().map(|start| (*start, line_from(text, *start))).collect();
    let full: Vec<(usize, &str)> = lines.into_iter().filter(|(_, line)| !line.trim().is_empty()).collect();
    let inside = |line: &str| line.trim_start().starts_with(sign);
    if full.iter().all(|(_, line)| inside(line)) {
        let bare = |(start, line): (usize, &str)| {
            let from = start + lead(line).len();
            let after = from + sign.len();
            let space = text[after..].starts_with(' ');
            Part { start: from, end: after + usize::from(space), with: String::new() }
        };
        return full.into_iter().map(bare).collect();
    }
    let across = full.iter().map(|(_, line)| lead(line).len()).min().unwrap_or(0);
    full.into_iter()
        .map(|(start, _)| Part { start: start + across, end: start + across, with: format!("{sign} ") })
        .collect()
}

pub(super) fn new_line(text: &str, span: &Span, code: &Code) -> Part {
    let before = &text[line_start(text, span.start())..span.start()];
    let further = if before.trim_end().ends_with(['{', '(', '[']) { &*code.indent } else { "" };
    Part::over(span, &format!("\n{}{further}", lead(before)))
}

fn spaced(text: &str, span: &Span, code: &Code) -> Part {
    if code.indent.contains('\t') {
        return Part::over(span, &code.indent);
    }
    let width = code.indent.len().max(1);
    let across = text[line_start(text, span.start())..span.start()].chars().count();
    Part::over(span, &" ".repeat(width - across % width))
}

pub(super) fn unspaced_part(text: &str, span: &Span, code: &Code) -> Option<Part> {
    let before = &text[line_start(text, span.caret)..span.caret];
    if !span.is_empty() || before.is_empty() || !before.chars().all(|letter| letter == ' ') {
        return None;
    }
    let width = code.indent.len().max(1);
    let back = (before.len() - 1) % width + 1;
    Some(Part { start: span.caret - back, end: span.caret, with: String::new() })
}

pub(super) fn closing(text: &str, span: &Span, typed: &str, code: &Code) -> Part {
    let before = &text[line_start(text, span.start())..span.start()];
    let alone = !code.indent.is_empty() && before == lead(before) && before.ends_with(&*code.indent);
    let back = if alone && matches!(typed, "}" | ")" | "]") { code.indent.len() } else { 0 };
    Part { start: span.start() - back, end: span.end(), with: typed.to_owned() }
}

pub(super) fn first_letter(text: &str, start: usize, caret: usize) -> usize {
    let letter = start + lead(line_from(text, start)).len();
    if start == line_start(text, start) && caret != letter { letter } else { start }
}

fn blocks(text: &str, spans: &[Span]) -> Vec<Range<usize>> {
    let mut blocks: Vec<Range<usize>> = Vec::new();
    for start in lines_touched(text, spans) {
        let end = start + line_from(text, start).len();
        match blocks.last_mut() {
            Some(last) if last.end + 1 == start => last.end = end,
            _ => blocks.push(start..end),
        }
    }
    blocks
}

fn moved_by(spans: &[Span], block: &Range<usize>, by: isize) -> Vec<Span> {
    let within = spans.iter().filter(|span| (block.start..=block.end).contains(&span.start()));
    let to = |at: usize| at.min(block.end).saturating_add_signed(by);
    within.map(|span| Span::new(to(span.anchor), to(span.caret))).collect()
}

fn swapped(text: &str, spans: &[Span], up: bool) -> (Vec<Part>, Vec<Span>) {
    let (mut parts, mut after) = (Vec::new(), Vec::new());
    for block in blocks(text, spans) {
        let lines = &text[block.clone()];
        if up && block.start > 0 {
            let start = line_start(text, block.start - 1);
            let above = &text[start..block.start - 1];
            parts.push(Part { start, end: block.end, with: format!("{lines}\n{above}") });
            after.extend(moved_by(spans, &block, -(above.len() as isize + 1)));
        } else if !up && block.end < text.len() {
            let below = line_from(text, block.end + 1);
            let end = block.end + 1 + below.len();
            parts.push(Part { start: block.start, end, with: format!("{below}\n{lines}") });
            after.extend(moved_by(spans, &block, below.len() as isize + 1));
        } else {
            after.extend(moved_by(spans, &block, 0));
        }
    }
    (parts, after)
}

fn copied(text: &str, spans: &[Span], up: bool) -> (Vec<Part>, Vec<Span>) {
    let (mut parts, mut after) = (Vec::new(), Vec::new());
    let mut added = 0;
    for block in blocks(text, spans) {
        let with = format!("{}\n", &text[block.clone()]);
        let own = if up { 0 } else { with.len() };
        after.extend(moved_by(spans, &block, (added + own) as isize));
        added += with.len();
        parts.push(Part { start: block.start, end: block.start, with });
    }
    (parts, after)
}

fn without_lines(text: &str, spans: &[Span]) -> (Vec<Part>, Vec<Span>) {
    let part = |block: Range<usize>| match block.end < text.len() {
        true => Part { start: block.start, end: block.end + 1, with: String::new() },
        false => Part { start: block.start.saturating_sub(1), end: block.end, with: String::new() },
    };
    let parts: Vec<Part> = blocks(text, spans).into_iter().map(part).collect();
    let after = spans.iter().map(|span| Span::at(carried(span.caret, &parts))).collect();
    (parts, after)
}

fn line_above(text: &str, spans: &[Span]) -> (Vec<Part>, Vec<Span>) {
    let starts: BTreeSet<usize> = spans.iter().map(|span| line_start(text, span.start())).collect();
    let part =
        |start: &usize| Part { start: *start, end: *start, with: format!("{}\n", lead(line_from(text, *start))) };
    let parts: Vec<Part> = starts.iter().map(part).collect();
    let after = starts.iter().map(|start| Span::at(carried(*start, &parts) - 1)).collect();
    (parts, after)
}

fn line_below(text: &str, span: &Span) -> Part {
    let start = line_start(text, span.caret);
    let line = line_from(text, start);
    Part::over(&Span::at(start + line.len()), &format!("\n{}", lead(line)))
}

fn whole_lines(text: &str, span: &Span) -> Span {
    let end = text[span.end()..].find('\n').map_or(text.len(), |end| span.end() + end + 1);
    Span::new(line_start(text, span.start()), end)
}

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn edit_lines(&mut self, sites: Vec<(usize, InputContent)>, command: TextCommand) -> Response<M> {
        let mut works = Vec::new();
        for (index, content) in sites {
            let Some(code) = &content.code else { continue };
            let spans = self.spans_at(index, &content);
            let text = &*content.text.text;
            let lines = lines_touched(text, &spans);
            let across = spans.iter().any(|span| text[span.start()..span.end()].contains('\n'));
            let kept = |parts: Vec<Part>| {
                let after = spans.iter().map(|span| span.carried(&parts)).collect();
                (parts, Some(after))
            };
            let placed = |(parts, after): (Vec<Part>, Vec<Span>)| (parts, Some(after));
            let (parts, after) = match command {
                TextCommand::Indent if across => kept(indented(text, &lines, code)),
                TextCommand::Indent => (spans.iter().map(|span| spaced(text, span, code)).collect(), None),
                TextCommand::Outdent => kept(outdented(text, &lines, code)),
                TextCommand::Comment => match &code.comment {
                    Some(sign) => kept(commented(text, &lines, sign)),
                    None => continue,
                },
                TextCommand::MoveLinesUp | TextCommand::MoveLinesDown => {
                    placed(swapped(text, &spans, command == TextCommand::MoveLinesUp))
                }
                TextCommand::CopyLinesUp | TextCommand::CopyLinesDown => {
                    placed(copied(text, &spans, command == TextCommand::CopyLinesUp))
                }
                TextCommand::DeleteLines => placed(without_lines(text, &spans)),
                TextCommand::LineAbove => placed(line_above(text, &spans)),
                TextCommand::LineBelow => (spans.iter().map(|span| line_below(text, span)).collect(), None),
                TextCommand::SelectLine => {
                    (Vec::new(), Some(spans.iter().map(|span| whole_lines(text, span)).collect()))
                }
                _ => continue,
            };
            works.push(Work { index, parts, after, content, styled: None });
        }
        match works.is_empty() {
            true => Response::ignored(),
            false => self.change_all(works),
        }
    }
}
