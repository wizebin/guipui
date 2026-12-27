use kurbo::{Affine, Point};
use svgtypes::{Length, LengthUnit, PointsParser, Transform};

const NAMED_FONT_SIZE: f64 = 16.0;
const SAME: f64 = 1e-9;

pub fn number(value: f64) -> String {
    let rounded = (value * 10_000.0).round() / 10_000.0;
    if rounded == 0.0 || !rounded.is_finite() { "0".to_owned() } else { rounded.to_string() }
}

fn fine(value: f64) -> String {
    let rounded = (value * 1e8).round() / 1e8;
    if rounded == 0.0 || !rounded.is_finite() { "0".to_owned() } else { rounded.to_string() }
}

pub fn length(text: &str, whole: f64) -> Option<f64> {
    let Length { number, unit } = text.trim().parse().ok()?;
    let pixels = match unit {
        LengthUnit::None | LengthUnit::Px => number,
        LengthUnit::Em => number * NAMED_FONT_SIZE,
        LengthUnit::Ex => number * NAMED_FONT_SIZE * 0.5,
        LengthUnit::In => number * 96.0,
        LengthUnit::Cm => number * 96.0 / 2.54,
        LengthUnit::Mm => number * 96.0 / 25.4,
        LengthUnit::Pt => number * 96.0 / 72.0,
        LengthUnit::Pc => number * 16.0,
        LengthUnit::Percent => number / 100.0 * whole,
    };
    pixels.is_finite().then_some(pixels)
}

pub fn points(text: &str) -> Vec<Point> {
    PointsParser::from(text).map(|(x, y)| Point::new(x, y)).filter(|point| point.is_finite()).collect()
}

pub fn write_points(points: &[Point]) -> String {
    let pairs: Vec<String> = points.iter().map(|point| format!("{},{}", number(point.x), number(point.y))).collect();
    pairs.join(" ")
}

pub fn transform(text: &str) -> Affine {
    let Ok(parsed) = text.parse::<Transform>() else { return Affine::IDENTITY };
    let affine = Affine::new([parsed.a, parsed.b, parsed.c, parsed.d, parsed.e, parsed.f]);
    if affine.is_finite() { affine } else { Affine::IDENTITY }
}

pub fn write_transform(affine: Affine) -> Option<String> {
    let [across, across_down, down_across, down, x, y] = affine.as_coeffs();
    let near = |value: f64, target: f64| (value - target).abs() < SAME;
    let straight = near(across, 1.0) && near(down, 1.0) && near(across_down, 0.0) && near(down_across, 0.0);
    match straight {
        true if near(x, 0.0) && near(y, 0.0) => None,
        true => Some(format!("translate({} {})", number(x), number(y))),
        false => Some(format!(
            "matrix({} {} {} {} {} {})",
            fine(across),
            fine(across_down),
            fine(down_across),
            fine(down),
            number(x),
            number(y)
        )),
    }
}

pub fn enlargement(affine: Affine) -> f64 {
    affine.determinant().abs().sqrt()
}

pub fn inverse(affine: Affine) -> Option<Affine> {
    let inverse = affine.inverse();
    (affine.determinant().abs() > 1e-12 && inverse.is_finite()).then_some(inverse)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: f64,
}

impl Ink {
    pub const BLACK: Ink = Ink::rgb(0, 0, 0);
    pub const WHITE: Ink = Ink::rgb(255, 255, 255);

    pub const fn rgb(red: u8, green: u8, blue: u8) -> Ink {
        Ink { red, green, blue, alpha: 1.0 }
    }

    pub fn parse(text: &str) -> Option<Ink> {
        let color: svgtypes::Color = text.trim().parse().ok()?;
        let alpha = (f64::from(color.alpha) / 255.0 * 1000.0).round() / 1000.0;
        Some(Ink { red: color.red, green: color.green, blue: color.blue, alpha })
    }

    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
    }

    pub fn hsv(&self) -> [f64; 3] {
        let [red, green, blue] = [self.red, self.green, self.blue].map(|channel| f64::from(channel) / 255.0);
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
        [hue / 6.0, if most > 0.0 { spread / most } else { 0.0 }, most]
    }

    pub fn from_hsv([hue, saturation, value]: [f64; 3], alpha: f64) -> Ink {
        let channel = |offset: f64| {
            let place = (offset + hue * 6.0).rem_euclid(6.0);
            let shade = value - value * saturation * place.min(4.0 - place).clamp(0.0, 1.0);
            (shade * 255.0).round() as u8
        };
        Ink { red: channel(5.0), green: channel(3.0), blue: channel(1.0), alpha }
    }
}
