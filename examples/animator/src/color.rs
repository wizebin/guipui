#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
}

impl Shade {
    pub fn rgb(&self) -> [u8; 3] {
        let place = self.hue.rem_euclid(1.0) * 6.0;
        let channel = |offset: f32| {
            let away = (offset + place) % 6.0;
            let fade = away.min(4.0 - away).clamp(0.0, 1.0);
            ((self.value - self.value * self.saturation * fade) * 255.0).round() as u8
        };
        [channel(5.0), channel(3.0), channel(1.0)]
    }

    pub fn of(color: [u8; 3]) -> Shade {
        let [red, green, blue] = color.map(|channel| f32::from(channel) / 255.0);
        let (most, least) = (red.max(green).max(blue), red.min(green).min(blue));
        let spread = most - least;
        let hue = if spread == 0.0 {
            0.0
        } else if most == red {
            ((green - blue) / spread).rem_euclid(6.0)
        } else if most == green {
            (blue - red) / spread + 2.0
        } else {
            (red - green) / spread + 4.0
        };
        Shade { hue: hue / 6.0, saturation: if most > 0.0 { spread / most } else { 0.0 }, value: most }
    }

    pub fn moved_to(self, color: [u8; 3]) -> Shade {
        let found = Shade::of(color);
        let hue = if found.saturation == 0.0 { self.hue } else { found.hue };
        let saturation = if found.value == 0.0 { self.saturation } else { found.saturation };
        Shade { hue, saturation, ..found }
    }
}

pub fn to_hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02X}{green:02X}{blue:02X}")
}

pub fn from_hex(text: &str) -> Option<[u8; 3]> {
    let digits: Vec<u8> = text
        .trim()
        .trim_start_matches('#')
        .chars()
        .map(|letter| letter.to_digit(16).map(|digit| digit as u8))
        .collect::<Option<_>>()?;
    match digits[..] {
        [red, green, blue] => Some([red * 17, green * 17, blue * 17]),
        [red, red_low, green, green_low, blue, blue_low] => {
            Some([red * 16 + red_low, green * 16 + green_low, blue * 16 + blue_low])
        }
        _ => None,
    }
}
