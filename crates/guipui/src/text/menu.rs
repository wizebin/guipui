//! The menu that text shows on a right click.

use crate::access::Role;
use crate::element::{Element, column, row, spacer, text, wrap};
use crate::geometry::{Insets, Point, Rect};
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
    /// What's selected, if a finger did that. The menu is to leave it in sight, and be large enough for one.
    pub around: Option<Rect>,
}

fn line<M: Clone>(item: &TextMenuItem, ink: Color, faint: Color, by_finger: bool) -> Element<M> {
    let title = item.command.title();
    let shortcuts = item.command.shortcuts();
    let lit = |paint| Paint { background: Some(Color::hex(0x3b_82f6).with_alpha(0.3)), ..paint };
    let line = row()
        .key(format!("text-menu-{title}"))
        .role(Role::MenuItem)
        .label(title)
        .height(if by_finger { 42 } else { 26 })
        .pad_xy(if by_finger { 11 } else { 10 }, 0)
        .gap(24)
        .radius(4)
        .align(Align::Center)
        .child(text(title).font_size(if by_finger { 15 } else { 13 }).color(if item.enabled { ink } else { faint }));
    let shortcut =
        || text(shortcuts.first().map_or(String::new(), ToString::to_string)).font_size(12).color(faint).decorative();
    let line = if by_finger { line } else { line.child(spacer()).child(shortcut()) };
    if item.enabled {
        line.on_press(item.command).hovered(lit).focused(lit).cursor(Cursor::Pointer)
    } else {
        line.disabled(true).disabled_look(|paint| paint)
    }
}

pub fn text_menu<M: Clone>(menu: &TextMenu) -> Element<M> {
    let dark = menu.ink.red + menu.ink.green + menu.ink.blue > 1.5;
    let (back, edge, ink) = match dark {
        true => (Color::hex(0x24_2832), Color::hex(0x3d_4350), Color::hex(0xe8_eaf0)),
        false => (Color::WHITE, Color::hex(0xcf_d3da), Color::hex(0x1c_1f26)),
    };
    let faint = ink.with_alpha(0.45);
    let by_finger = menu.around.is_some();
    let (menu_of, float) = match menu.around {
        Some(around) => (wrap(), Float::around(around).align(Align::Center).gap(8)),
        None => (column().min_width(170), Float::at(menu.at)),
    };
    // A finger's is short, and has no room for what can't be done.
    let items = menu.items.iter().filter(|item| item.enabled || !by_finger);
    menu_of
        .role(Role::Menu)
        .label("Text")
        .float(float)
        .focus_scope()
        .on_dismiss(TextCommand::Close)
        .blocks_pointer(true)
        .pad(4)
        .radius(7)
        .background(back)
        .border(1, edge)
        .soft_shadow(Color::BLACK.with_alpha(if dark { 0.5 } else { 0.18 }), Point::new(0.0, 6.0), 18)
        .children(items.flat_map(|item| {
            let rule = (item.apart && !by_finger).then(|| {
                column().height(1).margin(Insets { top: 4.0, right: 6.0, bottom: 4.0, left: 6.0 }).background(edge)
            });
            rule.into_iter().chain([line(item, ink, faint, by_finger)])
        }))
}
