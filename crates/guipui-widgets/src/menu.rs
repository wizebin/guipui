//! A menu's box and lines, and floating it over the page.

use guipui::access::Role;
use guipui::component::{Action, IntoAction};
use guipui::element::{Element, column, row, scroll, text};
use guipui::geometry::Point;
use guipui::paint::{Color, Paint};
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify, Length};

use crate::controls::divider;
use crate::theme::Theme;

pub enum MenuItem<M> {
    Choice {
        label: String,
        action: Option<Action<M>>,
        key: Option<String>,
        aside: Option<String>,
        danger: bool,
        autofocus: bool,
        chosen: bool,
        confirm: bool,
        private: bool,
    },
    Heading(String),
    Separator,
}

impl<M> MenuItem<M> {
    pub fn new<Marker>(label: impl Into<String>, action: impl IntoAction<M, Marker>) -> MenuItem<M> {
        MenuItem::Choice {
            label: label.into(),
            action: Some(action.into_action()),
            key: None,
            aside: None,
            danger: false,
            autofocus: false,
            chosen: false,
            confirm: false,
            private: false,
        }
    }

    pub fn key(mut self, name: impl Into<String>) -> MenuItem<M> {
        if let MenuItem::Choice { key, .. } = &mut self {
            *key = Some(name.into());
        }
        self
    }

    /// Words at the end of the line, as for a shortcut.
    pub fn aside(mut self, words: impl Into<String>) -> MenuItem<M> {
        if let MenuItem::Choice { aside, .. } = &mut self {
            *aside = Some(words.into());
        }
        self
    }

    pub fn disabled(mut self) -> MenuItem<M> {
        if let MenuItem::Choice { action, .. } = &mut self {
            *action = None;
        }
        self
    }

    /// In the colour of what can't be undone.
    pub fn danger(mut self) -> MenuItem<M> {
        if let MenuItem::Choice { danger, .. } = &mut self {
            *danger = true;
        }
        self
    }

    pub fn needs_confirmation(mut self) -> MenuItem<M> {
        if let MenuItem::Choice { confirm, .. } = &mut self {
            *confirm = true;
        }
        self
    }

    pub fn private(mut self) -> MenuItem<M> {
        if let MenuItem::Choice { private, .. } = &mut self {
            *private = true;
        }
        self
    }

    pub fn chosen(mut self) -> MenuItem<M> {
        if let MenuItem::Choice { chosen, .. } = &mut self {
            *chosen = true;
        }
        self
    }

    pub fn autofocus(mut self) -> MenuItem<M> {
        if let MenuItem::Choice { autofocus, .. } = &mut self {
            *autofocus = true;
        }
        self
    }
}

pub(crate) fn shadow(theme: &Theme) -> (Color, Point, f32) {
    let depth = if theme.background.red < 0.5 { 0.5 } else { 0.18 };
    (Color::BLACK.with_alpha(depth), Point::new(0.0, 8.0), 20.0)
}

/// How much of the window's height a menu takes before it scrolls.
const TALLEST: f32 = 0.95;

/// A menu's box and lines, which scroll if they're taller than the window. `popup` floats one.
pub fn menu<M: Clone>(theme: &Theme, items: Vec<MenuItem<M>>) -> Element<M> {
    tall_menu(theme, items, Length::Screen(TALLEST))
}

/// One that scrolls once it's taller than `tallest`.
pub fn tall_menu<M: Clone>(theme: &Theme, items: Vec<MenuItem<M>>, tallest: impl Into<Length>) -> Element<M> {
    filled(scroll().max_height(tallest), theme, items)
}

fn filled<M: Clone>(holder: Element<M>, theme: &Theme, items: Vec<MenuItem<M>>) -> Element<M> {
    let theme = *theme;
    let line = |item: MenuItem<M>| match item {
        MenuItem::Choice { label, action, key, aside, danger, autofocus, chosen, confirm, private } => {
            let ink = match (&action, danger) {
                (None, _) => theme.muted.with_alpha(0.6),
                (_, true) => theme.danger,
                _ => theme.text,
            };
            let lit = theme.accent.with_alpha(0.25);
            let choice = row()
                .pad_xy(10, 0)
                .height(theme.control - 4.0)
                .radius(theme.radius - 2.0)
                .align(Align::Center)
                .focused(|paint| Paint { background: Some(lit), ..paint })
                .hovered(|paint| Paint { background: Some(lit), ..paint })
                .cursor(Cursor::Pointer)
                .gap(24)
                .role(Role::MenuItem)
                .child(text(label.clone()).font_size(theme.text_size).color(ink))
                .child(aside.map(|words| {
                    row()
                        .expand(1)
                        .justify(Justify::End)
                        .child(text(words).font_size(theme.text_size - 1.0).color(theme.muted).decorative())
                }));
            let choice = match action {
                Some(action) => choice.on_press(action),
                None => choice.disabled(true).disabled_look(|paint| paint).cursor(Cursor::Default),
            };
            let choice = if autofocus { choice.autofocus() } else { choice };
            let choice = if chosen { choice.selected(true).background(theme.accent.with_alpha(0.12)) } else { choice };
            let choice = if confirm { choice.needs_confirmation() } else { choice };
            // What a private part is labelled can still be read. Its words can't, except by screen readers.
            let choice = if private { choice.private() } else { choice.label(label) };
            match key {
                Some(key) => choice.key(key),
                None => choice,
            }
        }
        MenuItem::Heading(label) => row()
            .pad_xy(10, 4)
            .child(text(label).font_size(theme.text_size - 3.0).color(theme.muted).role(Role::Heading).level(2)),
        MenuItem::Separator => column().pad_xy(0, 4).child(divider(&theme)),
    };
    let (color, offset, blur) = shadow(&theme);
    holder
        .pad(4)
        .min_width(160)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(color, offset, blur)
        .role(Role::Menu)
        .children(items.into_iter().map(line))
}

/// Floats something with the focus held inside. `close` happens on a press outside it, or on Escape.
pub fn popup<M: Clone, Marker>(content: Element<M>, float: Float, close: impl IntoAction<M, Marker>) -> Element<M> {
    content.float(float).focus_scope().on_dismiss(close)
}
