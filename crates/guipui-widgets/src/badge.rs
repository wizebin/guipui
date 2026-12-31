//! Badges, counts and people's initials.

use crate::theme::{Theme, Tint, ink_on};
use guipui::access::Role;
use guipui::element::{Element, row, stack, text};
use guipui::geometry::Insets;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::style::{Align, Justify};
use guipui::text::words::IntoText;

const HUES: [Color; 6] = [
    Color::hex(0x1f_67b8),
    Color::hex(0xb8_5220),
    Color::hex(0x00_7f67),
    Color::hex(0x8a_5f00),
    Color::hex(0xb0_3a70),
    Color::hex(0x0a_7a1c),
];

/// A word or two about something, such as what state it's in.
pub fn badge<M: Clone, Words>(theme: &Theme, label: impl IntoText<Words>, tint: Tint) -> Element<M> {
    let ink = tint.color(theme);
    row()
        .pad_xy(8, 3)
        .radius(10)
        .background(ink.with_alpha(0.15))
        .align(Align::Center)
        .child(text(label).font_size(theme.text_size - 2.0).weight(600).color(ink))
}

/// How many are waiting, or nothing when none are.
pub fn count_badge<M: Clone>(theme: &Theme, count: usize) -> Option<Element<M>> {
    let words = if count > 99 { "99+".to_owned() } else { count.to_string() };
    (count > 0).then(|| {
        row()
            .height(18)
            .min_width(18)
            .pad_xy(5, 0)
            .radius(9)
            .background(theme.danger)
            .align(Align::Center)
            .justify(Justify::Center)
            .label(count.to_string())
            .role(Role::Label)
            .child(text(words).font_size(theme.text_size - 3.0).weight(600).color(theme.on_accent))
    })
}

fn initials(name: &str) -> String {
    let mut firsts = name.split_whitespace().filter_map(|word| word.chars().next());
    let ends = [firsts.next(), firsts.next_back()];
    ends.into_iter().flatten().flat_map(char::to_uppercase).collect()
}

fn hue_of(name: &str) -> usize {
    name.bytes().fold(7usize, |mixed, byte| mixed.wrapping_mul(31).wrapping_add(usize::from(byte))) % HUES.len()
}

/// A round face with a person's initials, in a colour that's always the same for the same name.
pub fn avatar<M: Clone>(name: &str, side: f32) -> Element<M> {
    let fill = HUES[hue_of(name)];
    row()
        .size(side, side)
        .shrink(0)
        .radius(side * 0.5)
        .background(fill)
        .align(Align::Center)
        .justify(Justify::Center)
        .role(Role::Image)
        .label(name)
        .child(text(initials(name)).font_size(side * 0.38).weight(600).color(ink_on(fill)))
}

/// An `avatar` with a dot in its corner. `status` is what a screen reader says of it.
pub fn avatar_with_status<M: Clone>(theme: &Theme, name: &str, side: f32, tint: Tint, status: &str) -> Element<M> {
    let dot = (side * 0.3).max(8.0);
    let ring = Border { width: 2.0, colors: Sides::all(theme.surface) };
    stack()
        .size(side, side)
        .shrink(0)
        .role(Role::Image)
        .label(format!("{name}, {status}"))
        .child(avatar(name, side).decorative())
        .child(row().size(dot, dot).align_x(Align::End).align_y(Align::End).paint(Paint {
            background: Some(tint.color(theme)),
            border: Some(ring),
            radius: dot * 0.5,
            ..Paint::default()
        }))
}

/// Overlapping, and with how many more there are once there are `most`.
pub fn avatar_group<M: Clone>(theme: &Theme, names: &[&str], side: f32, most: usize) -> Element<M> {
    let ring = Border { width: 2.0, colors: Sides::all(theme.surface) };
    let ringed = |place: usize, inside: Element<M>| {
        let left = if place > 0 { -side * 0.3 } else { 0.0 };
        row()
            .margin(Insets { left, ..Insets::ZERO })
            .pad(2)
            .paint(Paint {
                background: Some(theme.surface),
                border: Some(ring),
                radius: side * 0.5 + 2.0,
                ..Paint::default()
            })
            .child(inside)
    };
    let shown = names.iter().take(most).enumerate().map(|(place, name)| ringed(place, avatar(name, side)));
    let left_out = names.len().saturating_sub(most);
    let more = (left_out > 0).then(|| {
        let count = text(format!("+{left_out}")).font_size(side * 0.36).weight(600).color(theme.text);
        let circle = row().size(side, side).radius(side * 0.5).background(theme.line);
        ringed(most, circle.align(Align::Center).justify(Justify::Center).child(count))
    });
    row().children(shown).child(more)
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_come_from_the_first_and_last_names() {
        assert_eq!(initials("Ada Byron Lovelace"), "AL");
        assert_eq!(initials("cher"), "C");
        assert_eq!(initials("  "), "");
    }
}
