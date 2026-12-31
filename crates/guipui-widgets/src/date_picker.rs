//! A day picked from a month that opens.

use std::sync::Arc;

use crate::controls::{Tone, button};
use crate::menu::{popup, shadow};
use crate::theme::{Theme, theme};
use crate::words::{Words, filled, words};
use guipui::access::Role;
use guipui::component::{Callback, Cx, Function, component};
use guipui::element::{Element, column, row, spacer, text};
use guipui::event::{Direction, Key};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify, Length, TextAlign};

use crate::dates::Date;
use crate::icons::{Icon, icon};

const DAY_WIDTH: f32 = 36.0;
const DAY_HEIGHT: f32 = 30.0;
const WEEKS: i64 = 6;

#[derive(Clone, Copy, Default, PartialEq)]
struct Bounds {
    earliest: Option<Date>,
    latest: Option<Date>,
}

impl Bounds {
    fn allows(&self, date: Date) -> bool {
        self.earliest.is_none_or(|earliest| date >= earliest) && self.latest.is_none_or(|latest| date <= latest)
    }

    fn hold(&self, date: Date) -> Date {
        let date = self.earliest.map_or(date, |earliest| date.max(earliest));
        self.latest.map_or(date, |latest| date.min(latest))
    }
}

#[derive(Clone, Copy)]
struct Shown {
    cursor: Date,
    chosen: Option<Date>,
    today: Date,
}

fn day_face<M: Clone>(theme: &Theme, words: &Words, date: Date, shown: Shown, allowed: bool) -> Element<M> {
    let chosen = shown.chosen == Some(date);
    let ink = match (chosen, allowed && date.month() == shown.cursor.month()) {
        (true, _) => theme.on_accent,
        (false, true) => theme.text,
        (false, false) => theme.muted.with_alpha(if allowed { 0.75 } else { 0.35 }),
    };
    let edge = match (date == shown.cursor, date == shown.today) {
        (true, _) => theme.focus,
        (false, true) => theme.line,
        (false, false) => Color::TRANSPARENT,
    };
    let background = chosen.then_some(theme.accent);
    let lit = if chosen { theme.accent } else { theme.accent.with_alpha(0.18) };
    row()
        .size(DAY_WIDTH, DAY_HEIGHT)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(Paint {
            background,
            border: Some(Border { width: 1.5, colors: Sides::all(edge) }),
            radius: theme.radius,
            ..Paint::default()
        })
        .hovered(|paint| Paint { background: allowed.then_some(lit).or(background), ..paint })
        .role(Role::Cell)
        .label(said(words, date))
        .selected(chosen)
        .child(text(date.day().to_string()).font_size(theme.text_size - 1.0).color(ink))
}

fn steered(from: Date, bounds: Bounds, direction: Direction) -> Date {
    let by = match direction {
        Direction::Left => -1,
        Direction::Right => 1,
        Direction::Up => -7,
        Direction::Down => 7,
    };
    bounds.hold(from.plus_days(by))
}

fn turner<M: Clone>(theme: &Theme, key: String, shape: Icon, label: &str) -> Element<M> {
    let lit = theme.accent.with_alpha(0.18);
    row()
        .key(key)
        .size(DAY_HEIGHT, DAY_HEIGHT)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(theme.ready(theme.radius))
        .hovered(|paint| Paint { background: Some(lit), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .role(Role::Button)
        .label(label)
        .child(icon(shape, 16.0, theme.muted))
}

/// Begin with `DatePickerProps::new`, and change what should be different.
pub struct DatePickerProps<M> {
    pub name: Arc<str>,
    pub value: Option<Date>,
    /// Ringed, and where it opens while nothing is picked. `Date::today` works it out.
    pub today: Date,
    /// Days before it can't be picked.
    pub earliest: Option<Date>,
    /// Days after it can't be picked.
    pub latest: Option<Date>,
    /// What's picked, as in "Leave". It shows until something is.
    pub placeholder: Arc<str>,
    pub width: f32,
    /// The day a week starts with. 0 is Sunday, and 1 Monday.
    pub week_starts: usize,
    /// How the day that's picked is written. Without one it's as in 9 Mar 2027.
    pub written: Option<Function<Date, String>>,
    pub on_change: Callback<Date, M>,
}

impl<M> DatePickerProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        placeholder: impl Into<Arc<str>>,
        value: Option<Date>,
        today: Date,
        on_change: Callback<Date, M>,
    ) -> DatePickerProps<M> {
        DatePickerProps {
            name: name.into(),
            value,
            today,
            earliest: None,
            latest: None,
            placeholder: placeholder.into(),
            width: 200.0,
            week_starts: 1,
            written: None,
            on_change,
        }
    }
}

impl<M> Clone for DatePickerProps<M> {
    fn clone(&self) -> DatePickerProps<M> {
        DatePickerProps {
            name: self.name.clone(),
            value: self.value,
            today: self.today,
            earliest: self.earliest,
            latest: self.latest,
            placeholder: self.placeholder.clone(),
            width: self.width,
            week_starts: self.week_starts,
            written: self.written.clone(),
            on_change: self.on_change.clone(),
        }
    }
}

impl<M> PartialEq for DatePickerProps<M> {
    fn eq(&self, other: &DatePickerProps<M>) -> bool {
        self.name == other.name
            && self.value == other.value
            && self.today == other.today
            && self.earliest == other.earliest
            && self.latest == other.latest
            && self.placeholder == other.placeholder
            && self.width == other.width
            && self.week_starts == other.week_starts
            && self.written == other.written
            && self.on_change == other.on_change
    }
}

/// The day in full, for a screen reader.
fn said(words: &Words, date: Date) -> String {
    let (weekday, month) = (&words.weekdays[date.weekday()], &words.months[date.month() as usize - 1]);
    filled(&words.weekday_day_month_year, &[weekday, &date.day().to_string(), month, &date.year().to_string()])
}

fn short(words: &Words, date: Date) -> String {
    let month: String = words.months[date.month() as usize - 1].chars().take(3).collect();
    filled(&words.day_month_year, &[&date.day().to_string(), &month, &date.year().to_string()])
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &DatePickerProps<M>) -> Element<M> {
    let theme = theme(cx);
    let phrases = words(cx);
    let DatePickerProps { name, value, today, earliest, latest, placeholder, width, week_starts, written, on_change } =
        props.clone();
    let bounds = Bounds { earliest, latest };
    let open = cx.state("open", || false);
    let close = open.setter();
    let start = bounds.hold(value.unwrap_or(today));
    let place = cx.state("cursor", || start);
    let (cursor, point) = (*place.get(), place.setter());
    let shown = Shown { cursor, chosen: value, today };
    let first = cursor.plus_days(1 - i64::from(cursor.day()));
    let lead = (first.weekday() + 7 - week_starts % 7) % 7;
    let day = |date: Date| {
        let allowed = bounds.allows(date);
        let face =
            day_face(&theme, &phrases, date, shown, allowed).key(format!("{name}-{}-{}", date.month(), date.day()));
        match allowed {
            true => face
                .cursor(Cursor::Pointer)
                .on_press((point.set(date), (close.set(false), on_change.call(date))))
                .focusable(false),
            false => face.cursor(Cursor::NotAllowed).blocks_pointer(true),
        }
    };
    let weeks = (0..WEEKS).map(|week| {
        row().role(Role::Row).children((0..7).map(|weekday| day(first.plus_days(week * 7 + weekday - lead as i64))))
    });
    let headings = (0..7).map(|offset| {
        text(phrases.weekdays[(week_starts + offset) % 7].chars().take(2).collect::<String>())
            .width(DAY_WIDTH)
            .text_align(TextAlign::Center)
            .font_size(theme.text_size - 3.0)
            .color(theme.muted)
            .decorative()
    });
    let month = column()
        .key(format!("{name}-days"))
        .paint(theme.ready(theme.radius))
        .focusable(true)
        .autofocus()
        .on_nav(move |direction| Some(point.set(steered(cursor, bounds, direction))))
        .on_press(bounds.allows(cursor).then(|| (close.set(false), on_change.call(cursor))))
        .role(Role::Grid)
        .label(filled(&phrases.arrows_choose_a_day, &[&said(&phrases, cursor)]))
        .children(weeks);
    let turn = |months: i32| point.set(bounds.hold(cursor.plus_months(months)));
    let title =
        text(filled(&phrases.month_year, &[&phrases.months[cursor.month() as usize - 1], &cursor.year().to_string()]));
    let (color, offset, blur) = shadow(&theme);
    let calendar = column()
        .key(format!("{name}-calendar"))
        .pad(10)
        .gap(6)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(color, offset, blur)
        .role(Role::Dialog)
        .label(&*phrases.choose_a_date)
        .shortcut(Key::PageUp, turn(-1))
        .shortcut(Key::PageDown, turn(1))
        .child(
            row()
                .align(Align::Center)
                .child(turner(&theme, format!("{name}-before"), Icon::Left, &phrases.month_before).on_press(turn(-1)))
                .child(
                    title
                        .key(format!("{name}-month"))
                        .expand(1)
                        .text_align(TextAlign::Center)
                        .font_size(theme.text_size)
                        .weight(600)
                        .color(theme.text),
                )
                .child(turner(&theme, format!("{name}-after"), Icon::Right, &phrases.month_after).on_press(turn(1))),
        )
        .child(row().pad_xy(2, 0).children(headings))
        .child(month)
        .child(bounds.allows(today).then(|| {
            row().child(spacer()).child(
                button(&theme, &*phrases.today, Tone::Quiet)
                    .key(format!("{name}-today"))
                    .height(28)
                    .on_press((point.set(today), (close.set(false), on_change.call(today)))),
            )
        }));
    let write = |date: Date| written.as_ref().map_or_else(|| short(&phrases, date), |written| written.call(date));
    let words = value.map_or_else(|| placeholder.to_string(), write);
    row()
        .key(&*name)
        .width(width)
        .height(theme.control)
        .max_width(Length::Parent(1.0))
        .pad_xy(10, 0)
        .gap(8)
        .align(Align::Center)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .transition(theme.ease)
        .cursor(Cursor::Pointer)
        .on_press((point.set(start), open.toggle()))
        .role(Role::Button)
        .label(&*placeholder)
        .value_text(value.map_or_else(|| phrases.nothing_picked.to_string(), |date| said(&phrases, date)))
        .expanded(*open.get())
        .child(
            text(words)
                .font_size(theme.text_size)
                .color(if value.is_some() { theme.text } else { theme.muted })
                .truncate()
                .expand(1),
        )
        .child(icon(Icon::Calendar, 16.0, theme.muted))
        .child(open.get().then(|| popup(calendar, Float::below().gap(4), close.set(false))))
}

/// A button that says what day is picked, and opens a month to pick from. The arrows go by days and weeks, and Page Up
/// and Page Down by months.
pub fn date_picker<M: Clone + Send + Sync + 'static>(props: DatePickerProps<M>) -> Element<M> {
    component(render::<M>, props)
}
