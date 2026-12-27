use guipui::paint::Color;

use crate::format::Format;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Violet,
    Pink,
}

impl Tint {
    pub const ALL: [Tint; 8] =
        [Tint::Red, Tint::Orange, Tint::Yellow, Tint::Green, Tint::Teal, Tint::Blue, Tint::Violet, Tint::Pink];

    pub fn title(self) -> &'static str {
        match self {
            Tint::Red => "Red",
            Tint::Orange => "Orange",
            Tint::Yellow => "Yellow",
            Tint::Green => "Green",
            Tint::Teal => "Teal",
            Tint::Blue => "Blue",
            Tint::Violet => "Violet",
            Tint::Pink => "Pink",
        }
    }

    pub fn color(self) -> Color {
        Color::hex(match self {
            Tint::Red => 0xE5_484D,
            Tint::Orange => 0xF0_7F1E,
            Tint::Yellow => 0xE2_B203,
            Tint::Green => 0x3F_B55F,
            Tint::Teal => 0x12_A594,
            Tint::Blue => 0x3B_82F6,
            Tint::Violet => 0x8E_5CE6,
            Tint::Pink => 0xE0_4F9F,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub id: u64,
    pub start: u64,
    pub end: u64,
    pub tint: Tint,
    pub format: Format,
    pub name: String,
}

/// The place of the one on top at an offset, which is the last of those there.
pub fn top_at(highlights: &[Highlight], at: u64) -> Option<usize> {
    highlights.iter().rposition(|it| it.start <= at && at < it.end)
}

#[cfg(test)]
mod tests;
