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

pub fn brightness(color: Color) -> f32 {
    let [red, green, blue, _] = color.with_alpha(1.0).linear_premultiplied();
    red * 0.2126 + green * 0.7152 + blue * 0.0722
}

pub fn ink_on(fill: Color) -> Color {
    let light = brightness(fill);
    if 1.05 / (light + 0.05) >= (light + 0.05) / 0.06 { Color::WHITE } else { Color::hex(0x11_1318) }
}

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tint {
    #[default]
    Neutral,
    Info,
    Good,
    Warning,
    Bad,
}

impl Tint {
    pub fn color(self, theme: &Theme) -> Color {
        let dark = theme.is_dark();
        match self {
            Tint::Neutral => theme.muted,
            Tint::Info => theme.accent,
            Tint::Good if dark => Color::hex(0x3c_cb7f),
            Tint::Good => Color::hex(0x0a_7a3b),
            Tint::Warning if dark => Color::hex(0xfb_b315),
            Tint::Warning => Color::hex(0x9a_5b00),
            Tint::Bad if dark => Color::hex(0xff_8080),
            Tint::Bad => Color::hex(0xc0_2323),
        }
    }
}
