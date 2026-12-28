use guipui::geometry::Point;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui_widgets::theme::Theme;

const LIGHT_SERIES: [Color; 6] = [
    Color::hex(0x25_7de0),
    Color::hex(0xf4_7230),
    Color::hex(0x00_b894),
    Color::hex(0xf2_a600),
    Color::hex(0xee_7fac),
    Color::hex(0x00_8a17),
];
const DARK_SERIES: [Color; 6] = [
    Color::hex(0x33_8ced),
    Color::hex(0xe7_6624),
    Color::hex(0x00_a888),
    Color::hex(0xd2_8e05),
    Color::hex(0xe2_4d8b),
    Color::hex(0x0a_ac23),
];

pub fn series_color(theme: &Theme, place: usize) -> Color {
    let hues = if theme.is_dark() { &DARK_SERIES } else { &LIGHT_SERIES };
    hues.get(place).copied().unwrap_or(theme.muted)
}

pub fn shadow(theme: &Theme) -> (Color, Point, f32) {
    let depth = if theme.is_dark() { 0.5 } else { 0.18 };
    (Color::BLACK.with_alpha(depth), Point::new(0.0, 6.0), 18.0)
}

pub fn card(theme: &Theme) -> Paint {
    Paint { radius: theme.radius * 1.5, ..theme.boxed(theme.surface, theme.line) }
}

pub fn ring_ready(theme: &Theme, radius: f32) -> Paint {
    let clear = Border { width: 2.0, colors: Sides::all(theme.focus.with_alpha(0.0)) };
    Paint { border: Some(clear), radius, ..Paint::default() }
}
