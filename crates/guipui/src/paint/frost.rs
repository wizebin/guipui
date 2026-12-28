//! Blurring what's behind something.

use crate::paint::raster::PixelRect;

const MOST_SPREAD: f32 = 128.0;
const LEAST_SPREAD: f32 = 0.1;
/// Wider than this, it's blurred at a smaller size, which looks the same and costs far less.
const WIDEST_AT_ONCE: f32 = 4.0;
const SMALLEST_PART: i32 = 16;

/// How to blur a part of what's drawn: shrink it by `step`, spread it across, then down. A GPU does the same sums.
#[derive(Clone, Debug, PartialEq)]
pub struct Frost {
    pub from: [i32; 2],
    pub step: i32,
    pub width: u32,
    pub height: u32,
    /// How far each pixel spreads, and how many away are counted, both at the smaller size.
    pub spread: f32,
    pub reach: i32,
    /// How large the surface it's read from is.
    pub surface: [i32; 2],
}

impl Frost {
    pub fn new(area: &PixelRect, surface: &PixelRect, spread: f32) -> Option<Frost> {
        if area.left >= area.right || area.top >= area.bottom || spread < LEAST_SPREAD {
            return None;
        }
        let spread = spread.min(MOST_SPREAD);
        let mut step = 1;
        while spread / step as f32 > WIDEST_AT_ONCE && step < SMALLEST_PART {
            step *= 2;
        }
        let margin = (spread * 3.0).ceil() as i32 + step;
        // Counted from the window's corner, so that what's blurred doesn't shimmer as the glass moves over it.
        let first = |edge: i32| (edge - margin).div_euclid(step) * step;
        let parts = |from: i32, to: i32| ((to + margin - from) as u32).div_ceil(step as u32);
        let (left, top) = (first(area.left), first(area.top));
        let small = spread / step as f32;
        Some(Frost {
            from: [left - surface.left, top - surface.top],
            step,
            width: parts(left, area.right),
            height: parts(top, area.bottom),
            spread: small,
            reach: (small * 3.0).ceil() as i32,
            surface: [surface.right - surface.left, surface.bottom - surface.top],
        })
    }
}
