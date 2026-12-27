use guipui::access::Role;
use guipui::element::{Element, row, stack, text};
use guipui::geometry::Insets;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::style::{Align, Justify};
use guipui_widgets::theme::Theme;

use crate::kit::look::{Tint, ink_on, series_color};

pub fn badge<M>(theme: &Theme, label: impl Into<String>, tint: Tint) -> Element<M> {
    let ink = tint.color(theme);
    row()
        .pad_xy(8, 3)
        .radius(10)
        .background(ink.with_alpha(0.15))
        .align(Align::Center)
        .child(text(label).font_size(theme.text_size - 2.0).weight(600).color(ink))
}

pub fn count_badge<M>(theme: &Theme, count: usize) -> Option<Element<M>> {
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
            .label(format!("{count} waiting"))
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
    name.bytes().fold(7usize, |mixed, byte| mixed.wrapping_mul(31).wrapping_add(usize::from(byte))) % 6
}

pub fn avatar<M>(theme: &Theme, name: &str, side: f32) -> Element<M> {
    let fill = series_color(theme, hue_of(name)).mix(Color::BLACK, 0.18);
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

pub fn avatar_with_status<M>(theme: &Theme, name: &str, side: f32, tint: Tint, status: &str) -> Element<M> {
    let dot = (side * 0.3).max(8.0);
    let ring = Border { width: 2.0, colors: Sides::all(theme.surface) };
    stack()
        .size(side, side)
        .shrink(0)
        .role(Role::Image)
        .label(format!("{name}, {status}"))
        .child(avatar(theme, name, side).decorative())
        .child(row().size(dot, dot).align_x(Align::End).align_y(Align::End).paint(Paint {
            background: Some(tint.color(theme)),
            border: Some(ring),
            radius: dot * 0.5,
            ..Paint::default()
        }))
}

pub fn avatar_group<M>(theme: &Theme, names: &[&str], side: f32, most: usize) -> Element<M> {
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
    let shown = names.iter().take(most).enumerate().map(|(place, name)| ringed(place, avatar(theme, name, side)));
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
