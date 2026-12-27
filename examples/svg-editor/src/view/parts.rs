use guipui::access::Role;
use guipui::component::{Action, Cx, IntoAction, component};
use guipui::element::{Element, column, row, text};
use guipui::event::Direction;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_widgets::controls::field;
use guipui_widgets::theme::{Theme, theme};

use super::icons::{Icon, icon};
use crate::app::Msg;
use crate::app::fields::{Field, Words};

pub fn icon_button(theme: &Theme, which: Icon, name: &str, lit: bool, does: Option<Msg>) -> Element<Msg> {
    let theme = *theme;
    let ink = if lit { theme.on_accent } else { theme.text };
    let face = if lit { theme.accent } else { theme.surface.with_alpha(0.0) };
    let over = if lit { theme.accent } else { theme.text.with_alpha(0.1) };
    let button = row()
        .size(theme.control, theme.control)
        .justify(Justify::Center)
        .align(Align::Center)
        .paint(theme.boxed(face, theme.line.with_alpha(0.0)))
        .role(Role::Button)
        .label(name)
        .hint(name)
        .child(icon(which, 16.0, ink));
    match does {
        Some(message) => button
            .hovered(|paint| Paint { background: Some(over), ..paint })
            .focused(|paint| theme.focused(paint))
            .cursor(Cursor::Pointer)
            .on_press(message),
        None => button.disabled(true),
    }
}

pub fn section(theme: &Theme, title: &str) -> Element<Msg> {
    column()
        .width(Length::Fill(1.0))
        .pad_xy(12, 10)
        .gap(8)
        .child(text(title).font_size(theme.text_size - 1.0).weight(600).color(theme.muted).role(Role::Heading))
}

pub fn pair(first: Element<Msg>, second: Option<Element<Msg>>) -> Element<Msg> {
    let second = second.unwrap_or_else(|| column().expand(1));
    row().width(Length::Fill(1.0)).gap(8).child(first).child(second)
}

pub fn choices(theme: &Theme, name: &str, options: Vec<(String, Msg)>, chosen: Option<usize>) -> Element<Msg> {
    let theme = *theme;
    let option = |(place, (label, message)): (usize, (String, Msg))| {
        let lit = chosen == Some(place);
        let clear = Border { width: 2.0, colors: Sides::all(theme.focus.with_alpha(0.0)) };
        let face = if lit { theme.accent } else { theme.accent.with_alpha(0.0) };
        let over = if lit { theme.accent } else { theme.text.with_alpha(0.08) };
        row()
            .expand(1)
            .height(theme.control - 4.0)
            .justify(Justify::Center)
            .align(Align::Center)
            .paint(Paint {
                background: Some(face),
                border: Some(clear),
                radius: theme.radius - 1.0,
                ..Paint::default()
            })
            .hovered(|paint| Paint { background: Some(over), ..paint })
            .focused(|paint| theme.focused(paint))
            .cursor(Cursor::Pointer)
            .on_press(message)
            .role(Role::Button)
            .selected(lit)
            .label(format!("{name}: {label}"))
            .child(text(label).font_size(theme.text_size - 1.0).color(if lit { theme.on_accent } else { theme.text }))
    };
    row()
        .width(Length::Fill(1.0))
        .pad(2)
        .paint(theme.boxed(theme.background, theme.line))
        .role(Role::Group)
        .label(name)
        .children(options.into_iter().enumerate().map(option))
}

#[derive(Clone, PartialEq)]
struct NumberProps {
    field: Field,
    mark: &'static str,
    label: &'static str,
    value: Option<f64>,
}

pub fn shown(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 { "0".to_owned() } else { rounded.to_string() }
}

fn number(cx: &mut Cx, props: &NumberProps) -> Element<Msg> {
    let theme = theme(cx);
    let NumberProps { field: which, mark, label, value } = props.clone();
    let draft = cx.state("draft", || None::<String>);
    let set = draft.setter();
    let written = draft.get().clone().unwrap_or_else(|| value.map(shown).unwrap_or_default());
    let typed = draft.get().as_ref().and_then(|typed| typed.trim().replace(',', ".").parse::<f64>().ok());
    let settle = move || {
        let clear = set.set(None).into_action();
        match typed.filter(|typed| value.is_none_or(|value| shown(value) != shown(*typed))) {
            Some(typed) => Action::Batch(vec![clear, Action::Send(Msg::Set(which, typed))]),
            None => clear,
        }
    };
    let submit = settle();
    let step = move |direction: Direction| {
        let by = match direction {
            Direction::Up => 1.0,
            Direction::Down => -1.0,
            _ => return None,
        };
        let next = typed.or(value)? + by;
        Some(Action::Batch(vec![set.set(None).into_action(), Action::Send(Msg::Set(which, next))]))
    };
    row()
        .expand(1)
        .gap(6)
        .align(Align::Center)
        .child(text(mark).font_size(theme.text_size - 1.0).color(theme.muted).min_width(14).decorative())
        .child(
            field(&theme, written)
                .key(format!("field-{which:?}"))
                .expand(1)
                .min_width(20)
                .pad_xy(8, 0)
                .label(label)
                .hint(label)
                .on_change(move |text: &str| set.set(Some(text.to_owned())))
                .on_submit(submit)
                .on_nav(step)
                .on_focus(move |focused| if focused { Action::Nothing } else { settle() }),
        )
}

pub fn number_field(which: Field, mark: &'static str, label: &'static str, value: Option<f64>) -> Element<Msg> {
    component(number, NumberProps { field: which, mark, label, value }).expand(1)
}

#[derive(Clone, PartialEq)]
struct WordsProps {
    words: Words,
    label: &'static str,
    empty: String,
    value: String,
}

fn words(cx: &mut Cx, props: &WordsProps) -> Element<Msg> {
    let theme = theme(cx);
    let WordsProps { words: which, label, empty, value } = props.clone();
    let draft = cx.state("draft", || None::<String>);
    let set = draft.setter();
    let written = draft.get().clone().unwrap_or(value);
    let typed = draft.get().clone();
    let settle = move || match typed.clone() {
        Some(typed) => Action::Batch(vec![set.set(None).into_action(), Action::Send(Msg::SetWords(which, typed))]),
        None => Action::Nothing,
    };
    let submit = settle();
    row()
        .width(Length::Fill(1.0))
        .gap(6)
        .align(Align::Center)
        .child(text(label).font_size(theme.text_size - 1.0).color(theme.muted).width(66).decorative())
        .child(
            field(&theme, written)
                .key(format!("words-{which:?}"))
                .expand(1)
                .min_width(20)
                .pad_xy(8, 0)
                .label(label)
                .placeholder(empty)
                .on_change(move |text: &str| set.set(Some(text.to_owned())))
                .on_submit(submit)
                .on_focus(move |focused| if focused { Action::Nothing } else { settle() }),
        )
}

pub fn words_field(which: Words, label: &'static str, empty: impl Into<String>, value: String) -> Element<Msg> {
    component(words, WordsProps { words: which, label, empty: empty.into(), value }).width(Length::Fill(1.0))
}

pub fn small(theme: &Theme, words: impl Into<String>, color: Color) -> Element<Msg> {
    text(words).font_size(theme.text_size - 1.0).color(color)
}
