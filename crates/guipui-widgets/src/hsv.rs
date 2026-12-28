//! Colours as hue, saturation and brightness, and as text.

use guipui::paint::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

impl Hsv {
    pub fn color(self) -> Color {
        let channel = |offset: f32| {
            let along = (offset + self.hue * 6.0).rem_euclid(6.0);
            self.value * (1.0 - self.saturation * along.min(4.0 - along).clamp(0.0, 1.0))
        };
        Color::srgb(channel(5.0), channel(3.0), channel(1.0))
    }
}

impl From<Color> for Hsv {
    fn from(color: Color) -> Hsv {
        let Color { red, green, blue, .. } = color;
        let value = red.max(green).max(blue);
        let spread = value - red.min(green).min(blue);
        let sector = if spread <= 0.0 {
            0.0
        } else if value == red {
            (green - blue) / spread
        } else if value == green {
            (blue - red) / spread + 2.0
        } else {
            (red - green) / spread + 4.0
        };
        let saturation = if value > 0.0 { spread / value } else { 0.0 };
        Hsv { hue: (sector / 6.0).rem_euclid(1.0), saturation, value }
    }
}

pub fn hex(color: Color) -> String {
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(color.red), byte(color.green), byte(color.blue))
}

pub fn parse_hex(text: &str) -> Option<Color> {
    let digits = text.trim().trim_start_matches('#');
    if !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let whole = match digits.len() {
        3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        6 => digits.to_owned(),
        _ => return None,
    };
    u32::from_str_radix(&whole, 16).ok().map(Color::hex)
}

#[cfg(test)]
mod tests {
    use super::{Hsv, hex, parse_hex};

    #[test]
    fn colours_survive_the_trip_through_hue_saturation_and_value() {
        for code in ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#3b82f6", "#8a1c4f", "#7f7f7f"] {
            let color = parse_hex(code).unwrap();
            assert_eq!(hex(Hsv::from(color).color()), code);
        }
    }

    #[test]
    fn only_whole_hex_codes_are_read() {
        assert_eq!(parse_hex("f0a"), parse_hex("#ff00aa"));
        for wrong in ["", "#", "#12", "#12345", "#gggggg", "blue", "#1234567", "\u{e9}\u{e9}\u{e9}"] {
            assert_eq!(parse_hex(wrong), None, "{wrong:?}");
        }
    }
}
