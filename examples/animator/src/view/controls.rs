use guipui::access::Role;
use guipui::component::Callback;
use guipui::element::{Element, column, row, text};
use guipui::geometry::Insets;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, TextAlign};
use guipui_widgets::controls::slider;

use crate::app::Msg;
use crate::view::THEME;
use crate::view::icons::{Icon, icon};

#[derive(Clone, Copy, PartialEq)]
pub struct Tool<'a> {
    pub icon: Icon,
    pub label: &'a str,
    pub keys: &'a str,
    pub on: bool,
    pub enabled: bool,
}

impl<'a> Tool<'a> {
    pub fn new(icon: Icon, label: &'a str) -> Tool<'a> {
        Tool { icon, label, keys: "", on: false, enabled: true }
    }

    pub fn keys(self, keys: &'a str) -> Tool<'a> {
        Tool { keys, ..self }
    }

    pub fn on(self, on: bool) -> Tool<'a> {
        Tool { on, ..self }
    }

    pub fn enabled(self, enabled: bool) -> Tool<'a> {
        Tool { enabled, ..self }
    }

    pub fn button(self, side: f32, message: Msg) -> Element<Msg> {
        let ink = if self.on { Color::WHITE } else { THEME.text };
        let face = if self.on { THEME.accent } else { THEME.raised.with_alpha(0.0) };
        let hint = if self.keys.is_empty() { self.label.to_owned() } else { format!("{}  {}", self.label, self.keys) };
        let clear = Border { width: 2.0, colors: Sides::all(THEME.focus.with_alpha(0.0)) };
        let paint = Paint { background: Some(face), radius: THEME.radius, border: Some(clear), ..Paint::default() };
        let button = row()
            .size(side, side)
            .shrink(0)
            .justify(Justify::Center)
            .align(Align::Center)
            .paint(paint)
            .role(Role::Button)
            .label(self.label)
            .hint(hint)
            .child(icon(self.icon, (side * 0.6).round(), ink).decorative());
        if !self.enabled {
            return button.disabled(true);
        }
        let lit = if self.on { THEME.accent.mix(Color::WHITE, 0.12) } else { THEME.line };
        button
            .hovered(|paint| Paint { background: Some(lit), ..paint })
            .focused(|paint| THEME.focused(paint))
            .cursor(Cursor::Pointer)
            .on_press(message)
    }

    pub fn toggle(self, side: f32, message: Msg) -> Element<Msg> {
        self.button(side, message).role(Role::Switch).checked(self.on)
    }
}

pub fn caption(words: impl Into<String>) -> Element<Msg> {
    text(words).font_size(12).color(THEME.muted)
}

pub fn value(words: impl Into<String>, width: f32) -> Element<Msg> {
    text(words).font_size(12).color(THEME.text).width(width)
}

pub fn heading(words: &str) -> Element<Msg> {
    text(words).font_size(12).weight(600).color(THEME.text).role(Role::Heading)
}

pub fn gauge(label: &str, share: f32, width: f32, shown: String, message: fn(f32) -> Msg) -> Element<Msg> {
    row()
        .gap(6)
        .align(Align::Center)
        .child(caption(label))
        .child(slider(&THEME, share, Callback::new(message)).width(width).label(label))
        .child(value(shown, 38.0))
}

pub fn separator() -> Element<Msg> {
    column().size(1, 20).margin(Insets::symmetric(4.0, 0.0)).background(THEME.line)
}

pub fn stepper(label: &str, count: u8, message: fn(i32) -> Msg) -> Element<Msg> {
    let (fewer, more) = (format!("Fewer {label}"), format!("More {label}"));
    row()
        .align(Align::Center)
        .role(Role::Group)
        .label(format!("{label}: {count}"))
        .child(Tool::new(Icon::Minus, &fewer).button(22.0, message(-1)))
        .child(text(count.to_string()).font_size(12).color(THEME.text).width(14).text_align(TextAlign::Center))
        .child(Tool::new(Icon::Plus, &more).button(22.0, message(1)))
}
