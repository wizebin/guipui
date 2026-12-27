use guipui::access::Role;
use guipui::element::{Element, column, row, text};
use guipui::geometry::{Insets, Rect};
use guipui::paint::{Color, Paint};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_widgets::theme::Theme;

use crate::app::Msg;
use crate::view::glyphs::{Glyph, glyph};

const SMALL: f32 = 12.0;

pub fn at(element: Element<Msg>, rect: Rect) -> Element<Msg> {
    element
        .absolute()
        .align_x(Align::Start)
        .align_y(Align::Start)
        .margin(Insets { left: rect.x, top: rect.y, ..Insets::ZERO })
        .size(rect.width, rect.height)
}

pub fn words(theme: &Theme, said: impl Into<String>) -> Element<Msg> {
    text(said).font_size(theme.text_size).color(theme.text)
}

pub fn small(theme: &Theme, said: impl Into<String>) -> Element<Msg> {
    text(said).font_size(SMALL).color(theme.muted)
}

fn pressable(theme: &Theme, paint: Paint) -> Element<Msg> {
    let theme = *theme;
    let lit = paint.background.unwrap_or(theme.surface).with_alpha(1.0).mix(theme.text, 0.1);
    row()
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(paint)
        .hovered(|paint| Paint { background: Some(lit), ..paint })
        .focused(|paint| theme.focused(Paint { background: Some(lit), ..paint }))
        .transition(theme.ease)
        .cursor(Cursor::Pointer)
        .role(Role::Button)
}

pub fn icon_button(theme: &Theme, key: &str, shape: Glyph, name: &str, press: Msg) -> Element<Msg> {
    pressable(theme, theme.boxed(theme.surface.with_alpha(0.0), theme.line.with_alpha(0.0)))
        .key(key)
        .size(28, 28)
        .on_press(press)
        .label(name)
        .hint(name)
        .child(glyph(shape, theme.muted, 16.0))
}

pub fn icon_text_button(theme: &Theme, key: &str, shape: Glyph, name: &str, press: Option<Msg>) -> Element<Msg> {
    let button = pressable(theme, theme.boxed(theme.raised, theme.line))
        .key(key)
        .height(30)
        .pad_xy(10, 0)
        .gap(6)
        .child(glyph(shape, theme.text, 15.0))
        .child(text(name).font_size(13).color(theme.text));
    match press {
        Some(press) => button.on_press(press),
        None => button.disabled(true),
    }
}

pub fn tile(theme: &Theme, key: &str, shape: Glyph, name: &str, hint: &str, press: Option<Msg>) -> Element<Msg> {
    let tile = pressable(theme, theme.boxed(theme.surface, theme.line))
        .vertical()
        .key(key)
        .width(Length::Fill(1.0))
        .height(66)
        .gap(6)
        .hint(hint)
        .label(name)
        .child(glyph(shape, theme.accent, 24.0))
        .child(text(name).font_size(SMALL).color(theme.text));
    match press {
        Some(press) => tile.on_press(press),
        None => tile.disabled(true),
    }
}

pub struct Choice {
    pub name: String,
    pub label: String,
    pub chosen: bool,
    pub press: Msg,
}

pub fn choices(theme: &Theme, key: &str, name: &str, all: Vec<Choice>) -> Element<Msg> {
    let theme = *theme;
    let one = |(place, choice): (usize, Choice)| {
        let (face, ink) = if choice.chosen {
            (theme.accent, theme.on_accent)
        } else {
            (theme.background.with_alpha(0.0), theme.text)
        };
        let paint = Paint { radius: theme.radius - 1.0, ..theme.boxed(face, face) };
        pressable(&theme, paint)
            .key(format!("{key}-{place}"))
            .width(Length::Fill(1.0))
            .height(26)
            .on_press(choice.press)
            .selected(choice.chosen)
            .label(choice.label)
            .child(text(choice.name).font_size(13).color(ink))
    };
    let strip = row()
        .width(Length::Fill(1.0))
        .pad(2)
        .gap(2)
        .paint(theme.boxed(theme.background, theme.line))
        .role(Role::Group)
        .label(name)
        .children(all.into_iter().enumerate().map(one));
    row()
        .width(Length::Fill(1.0))
        .align(Align::Center)
        .child(text(name).font_size(13).color(theme.muted).width(86))
        .child(strip.expand(1))
}

pub fn sheet(theme: &Theme) -> Element<Msg> {
    let edge = theme.line.mix(theme.text, 0.12);
    column()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .clip()
        .paint(Paint { radius: 12.0, ..theme.boxed(theme.background, edge) })
}

pub fn dot(color: Color, side: f32) -> Element<Msg> {
    column().size(side, side).radius(side * 0.5).background(color)
}
