//! The menu that text shows on a right click.

use crate::access::Role;
use crate::element::{Element, column, row, spacer, text};
use crate::geometry::{Insets, Point};
use crate::paint::{Color, Paint};
use crate::platform::Cursor;
use crate::style::{Align, Float};
use crate::text::commands::TextCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextMenuItem {
    pub command: TextCommand,
    pub enabled: bool,
    pub apart: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextMenu {
    pub at: Point,
    pub items: Vec<TextMenuItem>,
    pub ink: Color,
}

/// Which has fingers and no keys.
const ON_PHONE: bool = cfg!(any(target_os = "ios", target_os = "android"));

fn line<M>(item: &TextMenuItem, ink: Color, faint: Color) -> Element<M> {
    let title = item.command.title();
    let shortcuts = item.command.shortcuts();
    let shown = shortcuts.first().filter(|_| !ON_PHONE);
    let (height, size) = if ON_PHONE { (42, 16) } else { (26, 13) };
    let lit = |paint| Paint { background: Some(Color::hex(0x3b_82f6).with_alpha(0.3)), ..paint };
    let line = row()
        .key(format!("text-menu-{title}"))
        .role(Role::MenuItem)
        .label(title)
        .height(height)
        .pad_xy(10, 0)
        .gap(24)
        .radius(4)
        .align(Align::Center)
        .child(text(title).font_size(size).color(if item.enabled { ink } else { faint }))
        .child(spacer())
        .child(text(shown.map_or(String::new(), ToString::to_string)).font_size(12).color(faint).decorative());
    if item.enabled {
        line.on_press(item.command).hovered(lit).focused(lit).cursor(Cursor::Pointer)
    } else {
        line.disabled(true).disabled_look(|paint| paint)
    }
}

pub fn text_menu<M>(menu: &TextMenu) -> Element<M> {
    let dark = menu.ink.red + menu.ink.green + menu.ink.blue > 1.5;
    let (back, edge, ink) = match dark {
        true => (Color::hex(0x24_2832), Color::hex(0x3d_4350), Color::hex(0xe8_eaf0)),
        false => (Color::WHITE, Color::hex(0xcf_d3da), Color::hex(0x1c_1f26)),
    };
    let faint = ink.with_alpha(0.45);
    column()
        .role(Role::Menu)
        .label("Text")
        .float(Float::at(menu.at))
        .focus_scope()
        .on_dismiss(TextCommand::Close)
        .blocks_pointer(true)
        .min_width(170)
        .pad(4)
        .radius(7)
        .background(back)
        .border(1, edge)
        .soft_shadow(Color::BLACK.with_alpha(if dark { 0.5 } else { 0.18 }), Point::new(0.0, 6.0), 18)
        .children(menu.items.iter().flat_map(|item| {
            let rule = item.apart.then(|| {
                column().height(1).margin(Insets { top: 4.0, right: 6.0, bottom: 4.0, left: 6.0 }).background(edge)
            });
            rule.into_iter().chain([line(item, ink, faint)])
        }))
}
