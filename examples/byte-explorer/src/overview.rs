use std::io;
use std::ops::Range;
use std::sync::Arc;

use guipui::geometry::Rect;
use guipui::paint::Color;
use guipui::paint::canvas::Painter;

use crate::document::Snapshot;

const MOST_SLICES: u64 = 512;
const PIECES: u64 = 8;
const PIECE: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zeros,
    Repeated,
    Text,
    Data,
    Dense,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Text, Kind::Data, Kind::Dense, Kind::Zeros, Kind::Repeated];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Zeros => "Zeros",
            Kind::Repeated => "One value repeated",
            Kind::Text => "Text",
            Kind::Data => "Other data",
            Kind::Dense => "Packed or random",
        }
    }

    pub fn color(self, dark: bool) -> Color {
        Color::hex(match (self, dark) {
            (Kind::Zeros, true) => 0x3A_4256,
            (Kind::Zeros, false) => 0xC3_CAD6,
            (Kind::Repeated, true) => 0x8A_94A8,
            (Kind::Repeated, false) => 0x7D_8798,
            (Kind::Text, _) => 0x2F_9E8F,
            (Kind::Data, _) => 0x4F_7FE0,
            (Kind::Dense, _) => 0xE0_7B39,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    pub kind: Kind,
    /// How hard it is to guess the next byte, from 0 to 1.
    pub disorder: f32,
}

pub fn slices(length: u64) -> u64 {
    length.div_ceil(32).min(MOST_SLICES)
}

pub fn slice_range(slice: u64, length: u64) -> Range<u64> {
    let edge = |place: u64| (u128::from(length) * u128::from(place) / u128::from(slices(length).max(1))) as u64;
    edge(slice)..edge(slice + 1)
}

/// Looks at some slices. A large one is judged by a few pieces from all along it.
pub fn survey(snapshot: &Snapshot, which: Range<u64>) -> io::Result<Vec<Slice>> {
    which.map(|slice| look_at(snapshot, slice_range(slice, snapshot.length()))).collect()
}

fn look_at(snapshot: &Snapshot, range: Range<u64>) -> io::Result<Slice> {
    let size = range.end - range.start;
    let mut counts = [0u32; 256];
    let mut count = |bytes: &[u8]| bytes.iter().for_each(|byte| counts[*byte as usize] += 1);
    if size <= PIECES * PIECE {
        count(&snapshot.bytes(range)?);
    } else {
        let gap = (size - PIECE) / (PIECES - 1);
        for piece in 0..PIECES {
            let start = range.start + piece * gap;
            count(&snapshot.bytes(start..start + PIECE)?);
        }
    }
    Ok(judge(&counts))
}

fn judge(counts: &[u32; 256]) -> Slice {
    let all = counts.iter().sum::<u32>().max(1) as f32;
    let share = |count: u32| count as f32 / all;
    let bits: f32 = counts.iter().filter(|count| **count > 0).map(|count| -share(*count) * share(*count).log2()).sum();
    let disorder = bits / all.log2().clamp(1.0, 8.0);
    let words: u32 = (0..=255u8).filter(|byte| is_wordy(*byte)).map(|byte| counts[byte as usize]).sum();
    let kind = if share(counts[0]) > 0.98 {
        Kind::Zeros
    } else if counts.iter().any(|count| share(*count) > 0.98) {
        Kind::Repeated
    } else if share(words) > 0.9 {
        Kind::Text
    } else if disorder > 0.93 {
        Kind::Dense
    } else {
        Kind::Data
    };
    Slice { kind, disorder }
}

fn is_wordy(byte: u8) -> bool {
    byte.is_ascii_graphic() || matches!(byte, b' ' | b'\n' | b'\r' | b'\t')
}

/// Everything the strip shows, in shares of the whole file from 0 to 1.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub slices: Arc<Vec<Slice>>,
    pub of: usize,
    pub highlights: Vec<(f32, f32, Color)>,
    pub changes: Vec<f32>,
    pub changed: Color,
    pub dark: bool,
}

pub fn paint(painter: &mut Painter, picture: &Picture) {
    let size = painter.size();
    let step = size.height / picture.of.max(1) as f32;
    let scale = painter.scale();
    let whole = |y: f32| (y * scale).round() / scale;
    let (left, right) = (7.0, size.width - 11.0);
    for (place, slice) in picture.slices.iter().enumerate() {
        let width = 3.0 + (right - left - 3.0) * slice.disorder;
        let (top, bottom) = (whole(place as f32 * step), whole((place + 1) as f32 * step));
        let bar = Rect::new(left, top, width, bottom - top);
        painter.rect(bar, 0.0, slice.kind.color(picture.dark));
    }
    for (start, end, color) in &picture.highlights {
        let height = ((end - start) * size.height).max(3.0);
        let top = (start * size.height).min(size.height - height);
        painter.rect(Rect::new(size.width - 8.0, top, 5.0, height), 1.5, *color);
    }
    for place in &picture.changes {
        let top = (place * size.height - 1.0).clamp(0.0, size.height - 3.0);
        painter.rect(Rect::new(1.0, top, 4.0, 3.0), 1.0, picture.changed);
    }
}

#[cfg(test)]
mod tests;
