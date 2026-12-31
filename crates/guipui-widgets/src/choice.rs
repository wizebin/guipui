//! Choosing one of a few, and counting up and down.

use guipui::access::Role;
use guipui::component::IntoCallback;
use guipui::element::{Element, column, row, text, wrap};
use guipui::event::Direction;
use guipui::geometry::Axis;
use guipui::group::Group;
use guipui::paint::{Color, Paint};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, TextAlign};
use guipui::text::words::IntoText;

use crate::icons::{Icon, icon};
use crate::theme::Theme;

/// One of several, of which one is chosen. Put them in something with `Role::RadioGroup`.
pub fn radio<M: Clone, Words>(theme: &Theme, chosen: bool, label: impl IntoText<Words>) -> Element<M> {
    let theme = *theme;
    let edge = if chosen { theme.accent } else { theme.line };
    let dot = |color: Color| column().size(8, 8).radius(4).background(color);
    let circle = column()
        .size(18, 18)
        .shrink(0)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(Paint { radius: 9.0, ..theme.boxed(theme.background, edge) })
        .transition(theme.ease)
        .child(chosen.then(|| dot(theme.accent)));
    row()
        .gap(8)
        .pad_xy(4, 3)
        .align(Align::Center)
        .paint(theme.ready(theme.radius))
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role(Role::Radio)
        .checked(chosen)
        .child(circle)
        .child(text(label).font_size(theme.text_size).color(theme.text))
}

/// A few choices side by side in one control, of which one is chosen. They share what room there is, and go on to another
/// line rather than be cut short. `name` is its key.
pub fn segmented<M: Clone + 'static, Marker>(
    theme: &Theme,
    name: &str,
    labels: &[&str],
    selected: usize,
    on_select: impl IntoCallback<usize, M, Marker>,
) -> Element<M> {
    let on_select = on_select.into_callback();
    let theme = *theme;
    let segment = |(place, label): (usize, &&str)| {
        let chosen = place == selected;
        let face = if chosen { theme.accent } else { theme.accent.with_alpha(0.0) };
        let lit = if chosen { theme.accent } else { theme.accent.with_alpha(0.18) };
        row()
            .key(format!("{name}-{place}"))
            .expand(1)
            .pad_xy(8, 0)
            .height(theme.control - 8.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .paint(Paint { background: Some(face), ..theme.ready(theme.radius - 1.0) })
            .hovered(|paint| Paint { background: Some(lit), ..paint })
            .focused(|paint| theme.focused(paint))
            .transition(theme.ease)
            .cursor(Cursor::Pointer)
            .on_press(on_select.call(place))
            .role(Role::Tab)
            .selected(chosen)
            .child(text(*label).truncate().font_size(theme.text_size - 1.0).weight(500).color(if chosen {
                theme.on_accent
            } else {
                theme.text
            }))
    };
    wrap()
        .key(name)
        .pad(3)
        .gap(2)
        .align(Align::Center)
        .paint(theme.boxed(theme.background, theme.line))
        .group(Group::list(Axis::Horizontal))
        .role(Role::TabList)
        .children(labels.iter().enumerate().map(segment))
}

/// A whole number with a button at each side to change it by one. `name` is its key.
pub fn stepper<M: Clone + 'static, Marker>(
    theme: &Theme,
    name: &str,
    value: i32,
    (least, most): (i32, i32),
    on_change: impl IntoCallback<i32, M, Marker>,
) -> Element<M> {
    let on_change = on_change.into_callback();
    let theme = *theme;
    let moved = move |by: i32| (value + by).clamp(least, most);
    let end = |shape: Icon, by: i32, key: &str| {
        let able = moved(by) != value;
        let lit = theme.accent.with_alpha(0.18);
        let face = row()
            .key(format!("{name}-{key}"))
            .size(theme.control - 2.0, theme.control - 2.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .decorative()
            .child(icon(shape, 14.0, if able { theme.text } else { theme.muted.with_alpha(0.4) }));
        match able {
            true => face
                .hovered(|paint| Paint { background: Some(lit), radius: theme.radius, ..paint })
                .cursor(Cursor::Pointer)
                .on_press(on_change.call(moved(by)))
                .focusable(false),
            false => face.blocks_pointer(true),
        }
    };
    let (less, more) = (end(Icon::Minus, -1, "less"), end(Icon::Plus, 1, "more"));
    let nudged = on_change.clone();
    let nudge = move |direction: Direction| {
        let to = match direction {
            Direction::Left => moved(-1),
            Direction::Right => moved(1),
            _ => return None,
        };
        Some(nudged.call(to))
    };
    row()
        .key(name)
        .align(Align::Center)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .focusable(true)
        .on_nav(nudge)
        .role(Role::SpinButton)
        .value(value as f32)
        .range(least, most, 1)
        .child(less)
        .child(
            text(value.to_string())
                .width(40)
                .text_align(TextAlign::Center)
                .font_size(theme.text_size)
                .color(theme.text),
        )
        .child(more)
}
