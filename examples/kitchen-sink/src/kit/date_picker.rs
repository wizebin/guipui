use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, row, spacer, text};
use guipui::event::{Direction, Key};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify, Length, TextAlign};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::menu::popup;
use guipui_widgets::theme::{Theme, theme};

use crate::kit::dates::{Date, WEEKDAYS};
use crate::kit::look::{ring_ready, shadow};
use guipui_widgets::icons::{Icon, icon};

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

fn day_face<M>(theme: &Theme, date: Date, shown: Shown, allowed: bool) -> Element<M> {
    let chosen = shown.chosen == Some(date);
    let ink = match (chosen, allowed && date.month == shown.cursor.month) {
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
        .label(date.long())
        .selected(chosen)
        .child(text(date.day.to_string()).font_size(theme.text_size - 1.0).color(ink))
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

fn turner<M>(theme: &Theme, key: String, shape: Icon, label: &str) -> Element<M> {
    let lit = theme.accent.with_alpha(0.18);
    row()
        .key(key)
        .size(DAY_HEIGHT, DAY_HEIGHT)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(ring_ready(theme, theme.radius))
        .hovered(|paint| Paint { background: Some(lit), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .role(Role::Button)
        .label(label)
        .child(icon(shape, 16.0, theme.muted))
}

#[component]
pub fn date_picker<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    value: Option<Date>,
    today: Date,
    earliest: Option<Date>,
    latest: Option<Date>,
    #[prop(default = "Pick a date".into())] placeholder: Arc<str>,
    #[prop(default = 200.0)] width: f32,
    #[prop(default = 1)] week_starts: usize,
    #[prop(default = Callback::Nothing)] on_change: Callback<Date, M>,
) -> Element<M> {
    let theme = theme(cx);
    let bounds = Bounds { earliest, latest };
    let open = cx.state("open", || false);
    let close = open.setter();
    let start = bounds.hold(value.unwrap_or(today));
    let place = cx.state("cursor", || start);
    let (cursor, point) = (*place.get(), place.setter());
    let shown = Shown { cursor, chosen: value, today };
    let first = Date::new(cursor.year, cursor.month, 1);
    let lead = (first.weekday() + 7 - week_starts % 7) % 7;
    let day = |date: Date| {
        let allowed = bounds.allows(date);
        let face = day_face(&theme, date, shown, allowed).key(format!("{name}-{}-{}", date.month, date.day));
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
        text(&WEEKDAYS[(week_starts + offset) % 7][..2])
            .width(DAY_WIDTH)
            .text_align(TextAlign::Center)
            .font_size(theme.text_size - 3.0)
            .color(theme.muted)
            .decorative()
    });
    let month = column()
        .key(format!("{name}-days"))
        .paint(ring_ready(&theme, theme.radius))
        .focusable(true)
        .autofocus()
        .on_nav(move |direction| Some(point.set(steered(cursor, bounds, direction))))
        .on_press((close.set(false), on_change.call(cursor)))
        .role(Role::Grid)
        .label(format!("{}, arrows choose a day", cursor.long()))
        .children(weeks);
    let turn = |months: i32| point.set(bounds.hold(cursor.plus_months(months)));
    let title = text(format!("{} {}", cursor.month_name(), cursor.year));
    let (color, offset, blur) = shadow(&theme);
    let calendar = column()
        .key(format!("{name}-calendar"))
        .pad(10)
        .gap(6)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(color, offset, blur)
        .role(Role::Dialog)
        .label("Choose a date")
        .shortcut(Key::PageUp, turn(-1))
        .shortcut(Key::PageDown, turn(1))
        .child(
            row()
                .align(Align::Center)
                .child(turner(&theme, format!("{name}-before"), Icon::Left, "Month before").on_press(turn(-1)))
                .child(
                    title
                        .key(format!("{name}-month"))
                        .expand(1)
                        .text_align(TextAlign::Center)
                        .font_size(theme.text_size)
                        .weight(600)
                        .color(theme.text),
                )
                .child(turner(&theme, format!("{name}-after"), Icon::Right, "Month after").on_press(turn(1))),
        )
        .child(row().pad_xy(2, 0).children(headings))
        .child(month)
        .child(bounds.allows(today).then(|| {
            row().child(spacer()).child(
                button(&theme, "Today", Tone::Quiet)
                    .key(format!("{name}-today"))
                    .height(28)
                    .on_press((point.set(today), (close.set(false), on_change.call(today)))),
            )
        }));
    let words = value.map_or_else(|| placeholder.to_string(), Date::short);
    row()
        .key(name)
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
        .label(format!("{placeholder}, {}", value.map_or_else(|| "nothing picked".to_owned(), Date::long)))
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
