//! Buttons, fields, ticks, sliders and tabs.

use guipui::access::{Live, Role};
use guipui::component::{Action, IntoCallback};
use guipui::element::{Element, column, input, row, stack, text};
use guipui::event::{Direction, PointerEvent, PointerPhase};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui::text::words::IntoText;

use crate::icons::check;
use crate::theme::Theme;

/// How much a button asks to be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Primary,
    Quiet,
    Danger,
}

const NUDGE: f32 = 0.05;

/// Give it an `on_press`.
pub fn button<M: Clone, Words>(theme: &Theme, label: impl IntoText<Words>, tone: Tone) -> Element<M> {
    let theme = *theme;
    let (face, ink, edge) = match tone {
        Tone::Plain => (theme.surface, theme.text, theme.line),
        Tone::Primary => (theme.accent, theme.on_accent, theme.accent),
        Tone::Quiet => (theme.surface.with_alpha(0.0), theme.text, theme.line.with_alpha(0.0)),
        Tone::Danger => (theme.danger, theme.on_accent, theme.danger),
    };
    let lit = face.with_alpha(1.0).mix(theme.text, 0.1);
    row()
        .pad_xy(14, 0)
        .gap(8)
        .height(theme.control)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(theme.boxed(face, edge))
        .hovered(|paint| Paint { background: Some(lit), ..paint })
        .pressed(|paint| Paint { background: Some(lit.mix(Color::BLACK, 0.2)), ..paint })
        .focused(|paint| theme.focused(Paint { background: Some(lit), ..paint }))
        .transition(theme.ease)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role(Role::Button)
        .shrink(0)
        .child(text(label).truncate().font_size(theme.text_size).color(ink))
}

/// A square button that's only a picture. `name` says what it does, to a screen reader and as a hint.
pub fn icon_button<M: Clone>(theme: &Theme, name: &str, icon: Element<M>) -> Element<M> {
    let theme = *theme;
    let bare = theme.surface.with_alpha(0.0);
    let lit = theme.surface.mix(theme.text, 0.1);
    row()
        .size(theme.control, theme.control)
        .justify(Justify::Center)
        .align(Align::Center)
        .paint(theme.boxed(bare, bare))
        .hovered(|paint| paint.background(lit))
        .pressed(|paint| paint.background(lit.mix(Color::BLACK, 0.2)))
        .focused(|paint| theme.focused(paint.background(lit)))
        .transition(theme.ease)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role(Role::Button)
        .label(name)
        .hint(name)
        .child(icon)
}

/// Smaller, fainter words, as go under or beside something.
pub fn caption<M: Clone, Words>(theme: &Theme, words: impl IntoText<Words>) -> Element<M> {
    text(words).font_size(theme.text_size - 1.0).color(theme.muted)
}

/// A field with its name over it, and what's wrong with it, if anything, under it.
pub fn form_row<M: Clone>(theme: &Theme, name: &str, field: Element<M>, problem: Option<&str>) -> Element<M> {
    let theme = *theme;
    let field = field.label(name).when(problem.is_some(), |field| field.border(1.0, theme.danger));
    let wrong = problem.map(|words| {
        text(words).font_size(theme.text_size - 1.0).color(theme.danger).key("problem").live(Live::Polite)
    });
    column().gap(4).child(caption(&theme, name)).child(field).child(wrong)
}

/// A box around an `input`, which takes everything an `input` does. Give it a `label`, or put it in a `form_row`.
pub fn field<M: Clone>(theme: &Theme, value: impl Into<String>) -> Element<M> {
    let theme = *theme;
    input(value)
        .placeholder_color(theme.muted)
        .font_size(theme.text_size)
        .height(theme.control)
        .pad_xy(10, 0)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .transition(theme.ease)
}

/// A field for several lines, as tall as they are and never less than three. For one that scrolls, give it a `height`.
pub fn text_area<M: Clone>(theme: &Theme, value: impl Into<String>) -> Element<M> {
    let theme = *theme;
    input(value)
        .multiline()
        .placeholder_color(theme.muted)
        .font_size(theme.text_size)
        .min_height(theme.text_size * 1.25 * 3.0 + 16.0)
        .pad_xy(10, 8)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .transition(theme.ease)
}

/// `on_press` is where to change it.
pub fn checkbox<M: Clone, Words>(theme: &Theme, checked: bool, label: impl IntoText<Words>) -> Element<M> {
    let theme = *theme;
    let (fill, edge) = if checked { (theme.accent, theme.accent) } else { (theme.background, theme.line) };
    let tick = column()
        .size(18, 18)
        .justify(Justify::Center)
        .align(Align::Center)
        .paint(Paint { radius: 4.0, ..theme.boxed(fill, edge) })
        .transition(theme.ease)
        .child(checked.then(|| check(12.0, theme.on_accent)));
    labelled(&theme, tick, label).role(Role::Checkbox).checked(checked)
}

/// `on_press` is where to change it.
pub fn switch<M: Clone, Words>(theme: &Theme, on: bool, label: impl IntoText<Words>) -> Element<M> {
    let theme = *theme;
    let track = row()
        .size(36, 20)
        .pad(2)
        .radius(10)
        .background(if on { theme.accent } else { theme.line })
        .justify(if on { Justify::End } else { Justify::Start })
        .transition(theme.ease)
        .child(column().size(16, 16).radius(8).background(Color::WHITE));
    labelled(&theme, track, label).role(Role::Switch).checked(on)
}

fn labelled<M: Clone, Words>(theme: &Theme, control: Element<M>, label: impl IntoText<Words>) -> Element<M> {
    let theme = *theme;
    let label = label.into_text();
    row()
        .gap(8)
        .pad_xy(4, 3)
        .align(Align::Center)
        .paint(theme.ready(theme.radius))
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .focusable(true)
        .child(control)
        .child((!label.is_empty()).then(|| text(label).font_size(theme.text_size).color(theme.text)))
}

/// What a slider goes between, by how much, and how its value is said to a screen reader, as in
/// `Steps { least: 8.0, most: 72.0, step: 1.0, say: |size| format!("{size} points") }`.
#[derive(Clone, Copy, Debug)]
pub struct Steps {
    pub least: f32,
    pub most: f32,
    pub step: f32,
    pub say: fn(f32) -> String,
}

impl Steps {
    fn nearest(&self, value: f32) -> f32 {
        let steps = ((value - self.least) / self.step.max(f32::MIN_POSITIVE)).round();
        // Counted in whole steps to one where it can be, so 3 of 0.1 are 0.3.
        let to_one = (1.0 / self.step).round();
        let whole = to_one >= 1.0 && (to_one * self.step - 1.0).abs() < 1.0e-4;
        let along = if whole { steps / to_one } else { steps * self.step };
        (self.least + along).clamp(self.least, self.most)
    }
}

/// From 0 to 1, said as a percentage.
pub fn slider<M: Clone + 'static, Marker>(
    theme: &Theme,
    fraction: f32,
    on_change: impl IntoCallback<f32, M, Marker>,
) -> Element<M> {
    let on_change = on_change.into_callback();
    let fraction = fraction.clamp(0.0, 1.0);
    let set = move |value: f32| on_change.call(value.clamp(0.0, 1.0));
    slid(theme, fraction, move |by| fraction + by * NUDGE, set)
        .value(fraction)
        .value_text(format!("{:.0}%", fraction * 100.0))
        .range(0, 1, NUDGE)
}

/// Between two numbers, a step at a time. An arrow key moves it by one step.
pub fn stepped_slider<M: Clone + 'static, Marker>(
    theme: &Theme,
    value: f32,
    steps: Steps,
    on_change: impl IntoCallback<f32, M, Marker>,
) -> Element<M> {
    let on_change = on_change.into_callback();
    let Steps { least, most, step, say } = steps;
    let room = (most - least).max(f32::MIN_POSITIVE);
    let fraction = ((value - least) / room).clamp(0.0, 1.0);
    let change = on_change.clone();
    let set = move |along: f32| change.call(steps.nearest(least + along * room));
    slid(theme, fraction, move |by| (steps.nearest(value + by * step) - least) / room, set)
        .value(value)
        .value_text(say(value))
        .range(least, most, step)
        .on_set_value(move |value: f32| on_change.call(steps.nearest(value)))
}

/// `nudged` says where an arrow key takes it, and `set` hears of every change, both from 0 to 1.
fn slid<M: Clone + 'static>(
    theme: &Theme,
    fraction: f32,
    nudged: impl Fn(f32) -> f32 + Send + Sync + 'static,
    set: impl Fn(f32) -> Action<M> + Clone + Send + Sync + 'static,
) -> Element<M> {
    let theme = *theme;
    let (dragged, steered) = (set.clone(), set.clone());
    let follow = move |event: &PointerEvent| {
        let along = (event.local.x / event.size.width.max(1.0)).clamp(0.0, 1.0);
        (event.phase != PointerPhase::Up).then(|| dragged(along))
    };
    let nudge = move |direction: Direction| match direction {
        Direction::Left => Some(steered(nudged(-1.0).max(0.0))),
        Direction::Right => Some(steered(nudged(1.0).min(1.0))),
        _ => None,
    };
    // Never zero, so both ends of the track are laid out.
    let part = |weight: f32| row().expand(weight.max(1.0e-4));
    let rail = |weight: f32, color: Color| part(weight).height(6).radius(3).background(color);
    let across = || row().width(Length::Fill(1.0)).align(Align::Center);
    let thumb = column().size(14, 14).shrink(0).radius(7).background(Color::WHITE).border(1.0, theme.muted);
    row()
        .height(theme.control)
        .pad_xy(6, 0)
        .align(Align::Center)
        .paint(theme.ready(theme.radius))
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .focusable(true)
        .on_pointer(follow)
        .on_nav(nudge)
        .role(Role::Slider)
        .on_set_value(set)
        .child(
            stack()
                .expand(1)
                .align(Align::Center)
                .child(across().child(rail(fraction, theme.accent)).child(rail(1.0 - fraction, theme.line)))
                .child(across().child(part(fraction)).child(thumb).child(part(1.0 - fraction))),
        )
}

/// Told which is pressed. Show what belongs to `selected` under it yourself.
pub fn tabs<M: Clone + 'static, Marker>(
    theme: &Theme,
    labels: &[&str],
    selected: usize,
    on_select: impl IntoCallback<usize, M, Marker>,
) -> Element<M> {
    let on_select = on_select.into_callback();
    let theme = *theme;
    let tab = |(place, label): (usize, &&str)| {
        let chosen = place == selected;
        let under = if chosen { theme.accent } else { theme.accent.with_alpha(0.0) };
        let clear = Color::TRANSPARENT;
        let edge = Border { width: 2.0, colors: Sides { top: clear, left: clear, right: clear, bottom: under } };
        row()
            .key(format!("tab-{place}"))
            .pad_xy(12, 0)
            .height(theme.control)
            .shrink(0)
            .align(Align::Center)
            .paint(Paint { border: Some(edge), ..Paint::default() })
            .focused(|paint| Paint { background: Some(theme.raised), ..paint })
            .hovered(|paint| Paint { background: Some(theme.raised), ..paint })
            .transition(theme.ease)
            .cursor(Cursor::Pointer)
            .on_press(on_select.call(place))
            .role(Role::Tab)
            .selected(chosen)
            .position(place + 1, labels.len())
            .child(text(*label).font_size(theme.text_size).color(if chosen { theme.text } else { theme.muted }))
    };
    row().gap(2).role(Role::TabList).children(labels.iter().enumerate().map(tab))
}

/// A `column` with a background and an edge.
pub fn panel<M: Clone>(theme: &Theme) -> Element<M> {
    column().pad(16).gap(12).paint(Paint { radius: theme.radius * 1.5, ..theme.boxed(theme.surface, theme.line) })
}

pub fn divider<M: Clone>(theme: &Theme) -> Element<M> {
    row().height(1).width(Length::Fill(1.0)).background(theme.line).role(Role::Separator)
}
