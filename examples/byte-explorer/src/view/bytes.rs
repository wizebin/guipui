use std::ops::Range;

use guipui::element::{Element, TextEntry, column, rich, row, stack, text};
use guipui::event::{Key, PointerEvent, ScrollEvent};
use guipui::geometry::{Insets, Point, Rect};
use guipui::paint::{Color, Transform};
use guipui::platform::Cursor;
use guipui::style::Length;
use guipui::text::rich::{RichText, TextStyle};

use crate::app::{App, Msg};
use crate::format::{Cell, Stretch, brief, cells};
use crate::highlight::top_at;
use crate::rows::{EDGE, FONT_SIZE, LETTER, ROW, letters_to, offset_digits, offset_width, side_width};
use crate::view::{MONO, SIDE_KEYS};

pub fn bytes(app: &App) -> Element<Msg> {
    let stretch = app.stretch();
    let sides = (0..2).filter(|side| app.formats[*side].is_some());
    let across = Transform { translate: Point::new(-app.rows.across, 0.0), ..Transform::default() };
    let heads = row().transform(across).child(offsets_head(app)).children(sides.clone().map(|side| head(app, side)));
    let columns = row()
        .height(Length::Fill(1.0))
        .transform(across)
        .child(offsets(app))
        .children(sides.map(|side| self::side(app, side, &stretch)));
    column()
        .expand(1)
        .height(Length::Fill(1.0))
        .clip()
        .child(row().width(Length::Fill(1.0)).height(28).shrink(0).clip().background(app.theme.surface).child(heads))
        .child(
            column()
                .key("bytes")
                .width(Length::Fill(1.0))
                .expand(1)
                .clip()
                .on_layout(Msg::Resized)
                .on_scroll(|event: &ScrollEvent| Msg::Scrolled(event.delta))
                .child(columns),
        )
}

fn mono(words: impl Into<String>, color: Color) -> Element<Msg> {
    text(words.into()).font(MONO).font_size(FONT_SIZE).color(color)
}

fn offsets_head(app: &App) -> Element<Msg> {
    row().width(offset_width(app.length())).pad_xy(EDGE, 6).shrink(0).child(mono("Offset", app.theme.muted))
}

fn head(app: &App, side: usize) -> Element<Msg> {
    let (per_row, columns) = (app.rows.per_row, app.columns(side));
    let words = if columns < 3 {
        app.format(side).title().split([',', '(']).next().map(str::trim_end).unwrap_or_default().to_owned()
    } else {
        let mut words = String::new();
        for place in 0..per_row {
            let gap = letters_to(place, columns) - words.len();
            words.push_str(&" ".repeat(gap));
            words.push_str(&format!("{place:02X}"));
        }
        words
    };
    row()
        .width(side_width(per_row, columns))
        .shrink(0)
        .pad_xy(EDGE, 6)
        .clip()
        .decorative()
        .child(mono(words, app.theme.muted).truncate())
}

fn moved(app: &App) -> Transform {
    Transform { translate: Point::new(0.0, -app.rows.into), ..Transform::default() }
}

fn shown_rows(app: &App) -> impl Iterator<Item = Range<u64>> + use<> {
    let (range, per_row) = (app.rows.in_view(), app.rows.per_row);
    let rows = range.start / per_row..range.end.div_ceil(per_row);
    rows.map(move |row| row * per_row..(row * per_row).saturating_add(per_row).min(range.end))
}

fn offsets(app: &App) -> Element<Msg> {
    let digits = offset_digits(app.length());
    let here = app.head / app.rows.per_row;
    let lines = shown_rows(app).map(|range| {
        let current = range.start / app.rows.per_row == here;
        let color = if current { app.theme.text } else { app.theme.muted };
        row().height(ROW).shrink(0).pad_xy(EDGE, 3).child(mono(format!("{:0digits$X}", range.start), color))
    });
    column()
        .width(offset_width(app.length()))
        .height(Length::Fill(1.0))
        .shrink(0)
        .clip()
        .background(app.theme.surface)
        .child(column().transform(moved(app)).children(lines))
}

fn side(app: &App, side: usize, stretch: &Stretch) -> Element<Msg> {
    let theme = app.theme;
    let width = side_width(app.rows.per_row, app.columns(side));
    let lines = shown_rows(app).map(|range| line(app, side, stretch, range));
    let (entry, told) = entry(app, side, stretch);
    column()
        .key(SIDE_KEYS[side])
        .width(width)
        .height(Length::Fill(1.0))
        .shrink(0)
        .clip()
        .cursor(Cursor::Text)
        .border(1, Color::TRANSPARENT)
        .focused(move |paint| paint.border(1, theme.accent.with_alpha(0.6)))
        .label(format!("Bytes as {}", app.format(side).title()))
        .description(told)
        .text_entry(entry)
        .focusable(true)
        .on_pointer(move |event: &PointerEvent| Msg::Pointer(side, *event))
        .on_focus(move |focused| Msg::Entered(side, focused))
        .on_key(pressed)
        .on_text(|typed: &str| Msg::Typed(typed.to_owned()))
        .on_paste(|pasted: &str| Msg::Typed(pasted.to_owned()))
        .child(column().transform(moved(app)).children(lines))
}

fn pressed(key: Key) -> Option<Msg> {
    match key {
        Key::Space => Some(Msg::Typed(" ".to_owned())),
        Key::Backspace | Key::Escape | Key::Left | Key::Right | Key::Up | Key::Down => Some(Msg::Pressed(key)),
        Key::Home | Key::End | Key::PageUp | Key::PageDown => Some(Msg::Pressed(key)),
        _ => None,
    }
}

/// The row that the selection ends on, as text with a caret in it, for a screen reader and a phone's keyboard.
fn entry(app: &App, side: usize, stretch: &Stretch) -> (TextEntry, String) {
    let selection = app.selection();
    let row = app.head / app.rows.per_row * app.rows.per_row;
    let range = row..(row + app.rows.per_row).min(app.length());
    let mut words = String::new();
    let (mut anchor, mut caret) = (0, 0);
    for cell in cells(stretch, range, app.format(side), app.highlights_on(side)) {
        if cell.range.contains(&app.head) {
            (anchor, caret) = (words.len(), words.len() + cell.words.len());
        }
        words.push_str(&cell.words);
        words.push(' ');
    }
    let y = (row / app.rows.per_row).saturating_sub(app.rows.top).min(1 << 16) as f32 * ROW - app.rows.into;
    let x = EDGE + letters_to(app.head - row, app.columns(side)) as f32 * LETTER;
    let entry = TextEntry {
        text: words.into(),
        anchor,
        caret,
        caret_area: Rect::new(x, y, LETTER, ROW),
        ..TextEntry::default()
    };
    let start = stretch.get(selection.start..selection.end.min(selection.start + 8)).unwrap_or_default();
    (entry, format!("{}. {}", app.told_selection(), brief(start, 8)))
}

/// Joins neighbours with the same colour, and gives each run its place on the row.
fn bands(range: &Range<u64>, columns: usize, color_at: impl Fn(u64) -> Option<Color>) -> Vec<(f32, f32, Color)> {
    let mut bands: Vec<(Range<u64>, Color)> = Vec::new();
    for at in range.clone() {
        let Some(color) = color_at(at) else { continue };
        match bands.last_mut() {
            Some((band, own)) if band.end == at && *own == color => band.end = at + 1,
            _ => bands.push((at..at + 1, color)),
        }
    }
    let around = if columns > 1 { LETTER * 0.5 } else { 0.0 };
    let place = |at: u64| letters_to(at - range.start, columns) as f32 * LETTER;
    let edges = |band: Range<u64>| (place(band.start) - around, place(band.end - 1) + columns as f32 * LETTER - around);
    bands
        .into_iter()
        .map(|(band, color)| {
            let (left, right) = edges(band);
            (EDGE + left, right - left, color)
        })
        .collect()
}

fn block(left: f32, width: f32, color: Color) -> Element<Msg> {
    column()
        .absolute()
        .margin(Insets { left, top: 1.0, ..Insets::ZERO })
        .size(width, ROW - 2.0)
        .radius(3)
        .background(color)
        .decorative()
}

fn line(app: &App, side: usize, stretch: &Stretch, range: Range<u64>) -> Element<Msg> {
    let theme = &app.theme;
    let columns = app.columns(side);
    let highlight = |at: u64| {
        top_at(&app.highlights, at)
            .map(|place| app.highlights[place].tint.color().with_alpha(if theme.is_dark() { 0.28 } else { 0.22 }))
    };
    let selection = app.selection();
    let strength = if app.focused == Some(side) { 0.55 } else { 0.32 };
    let selected = |at: u64| selection.contains(&at).then(|| theme.accent.with_alpha(strength));
    let lasting = bands(&range, columns, highlight).into_iter().chain(bands(&range, columns, selected));
    let blocks = lasting.map(|(left, width, color)| block(left, width, color));
    let values = cells(stretch, range.clone(), app.format(side), app.highlights_on(side));
    let caret = (app.focused == Some(side) && range.contains(&app.head)).then(|| {
        let half = if app.is_half_typed() { 1.0 } else { 0.0 };
        let left = EDGE + (letters_to(app.head - range.start, columns) as f32 + half) * LETTER;
        column()
            .absolute()
            .margin(Insets { left: left - 1.0, top: 3.0, ..Insets::ZERO })
            .size(2, ROW - 6.0)
            .background(theme.text)
            .decorative()
    });
    stack()
        .size(side_width(app.rows.per_row, columns), ROW)
        .shrink(0)
        .children(blocks)
        .child(row().pad_xy(EDGE, 3).child(words(app, &values, range.start, columns)))
        .child(caret)
}

fn words(app: &App, values: &[Cell], start: u64, columns: usize) -> Element<Msg> {
    let theme = &app.theme;
    let changes = app.document.as_ref().map(|document| document.now());
    let changed = if theme.is_dark() { Color::hex(0xFF_B454) } else { Color::hex(0xB4_4A00) };
    let mut words = RichText::new();
    let mut at = 0;
    for value in values {
        let first = letters_to(value.range.start - start, columns);
        let last = letters_to(value.range.end - 1 - start, columns) + columns.max(2) - 1;
        let long = value.words.chars().count();
        let begin = if value.from_right { last.saturating_sub(long).max(first) } else { first };
        words = words.and(" ".repeat(begin.saturating_sub(at)));
        let style = TextStyle::new();
        let style = if changes.is_some_and(|now| now.is_changed(value.range.clone())) {
            style.color(changed).underline()
        } else if value.faint {
            style.color(theme.muted.with_alpha(0.65))
        } else {
            style
        };
        words = words.styled(&value.words, style);
        at = begin + long;
    }
    rich(words).font(MONO).font_size(FONT_SIZE).color(theme.text).truncate()
}
