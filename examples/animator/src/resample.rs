use crate::raster::{CLEAR, Flat, Pixel};

const CRISP: f32 = 3.0;
const WHOLE: u16 = 256;

pub struct Taps {
    each: usize,
    first: Vec<Option<u32>>,
    weights: Vec<u16>,
}

impl Taps {
    pub fn new(start: f32, step: f32, count: u32, length: u32) -> Taps {
        let each = if step <= 1.0 { 2 } else { step.ceil() as usize + 1 };
        let mut taps = Taps { each, first: Vec::new(), weights: Vec::with_capacity(count as usize * each) };
        for index in 0..count {
            let center = start + (index as f32 + 0.5) * step;
            if center < 0.0 || center >= length as f32 {
                taps.first.push(None);
                taps.weights.extend(std::iter::repeat_n(0, each));
                continue;
            }
            let mut shares = vec![0.0; each];
            let first = if step <= 1.0 / CRISP {
                shares[0] = 1.0;
                center.floor()
            } else if step <= 1.0 {
                let from = (center - 0.5).floor();
                shares[1] = center - 0.5 - from;
                shares[0] = 1.0 - shares[1];
                from
            } else {
                let (left, right) = (center - step * 0.5, center + step * 0.5);
                for (place, share) in shares.iter_mut().enumerate() {
                    let pixel = left.floor() + place as f32;
                    *share = ((pixel + 1.0).min(right) - pixel.max(left)).max(0.0) / step;
                }
                left.floor()
            };
            taps.push(first as i64, &shares, length);
        }
        taps
    }

    fn push(&mut self, first: i64, shares: &[f32], length: u32) {
        let last = i64::from(length) - 1;
        let start = first.clamp(0, (last + 1 - shares.len() as i64).max(0));
        let mut weights = vec![0; shares.len()];
        // Rounding the running total and not each share keeps the sum exact however many there are.
        let (mut total, mut given) = (0.0, 0);
        for (place, share) in shares.iter().enumerate() {
            let pixel = (first + place as i64).clamp(0, last);
            total += share;
            let reached = ((total * WHOLE as f32).round() as u16).min(WHOLE);
            weights[(pixel - start) as usize] += reached - given;
            given = reached;
        }
        self.first.push(Some(start as u32));
        self.weights.extend(weights);
    }

    fn at(&self, index: usize) -> Option<(usize, &[u16])> {
        let first = self.first[index]? as usize;
        Some((first, &self.weights[index * self.each..(index + 1) * self.each]))
    }

    fn reach(&self) -> Option<(usize, usize)> {
        let firsts = || self.first.iter().flatten();
        Some((*firsts().min()? as usize, *firsts().max()? as usize + self.each))
    }
}

pub fn resample(from: &Flat, across: &Taps, down: &Taps, mut put: impl FnMut(usize, usize, Pixel)) {
    let Some((left, right)) = across.reach() else { return };
    let right = right.min(from.width as usize);
    let mut line = vec![[0u16; 4]; right - left];
    for y in 0..down.first.len() {
        let Some((first, weights)) = down.at(y) else { continue };
        line.fill([0; 4]);
        for (place, weight) in weights.iter().enumerate().filter(|(_, weight)| **weight > 0) {
            let row = &from.pixels[(first + place) * from.width as usize..][left..right];
            for (sum, pixel) in line.iter_mut().zip(row) {
                *sum = std::array::from_fn(|channel| sum[channel] + u16::from(pixel[channel]) * weight);
            }
        }
        for x in 0..across.first.len() {
            let Some((first, weights)) = across.at(x) else { continue };
            let sum = line[first - left..].iter().zip(weights).fold([0u32; 4], |sum, (pixel, weight)| {
                std::array::from_fn(|channel| sum[channel] + u32::from(pixel[channel]) * u32::from(*weight))
            });
            put(x, y, sum.map(|channel| ((channel + (1 << 15)) >> 16) as u8));
        }
    }
}

pub fn resized(from: &Flat, width: u32, height: u32) -> Flat {
    let mut to = Flat::new(width, height, CLEAR);
    let across = Taps::new(0.0, from.width as f32 / width as f32, width, from.width);
    let down = Taps::new(0.0, from.height as f32 / height as f32, height, from.height);
    resample(from, &across, &down, |x, y, pixel| to.pixels[y * width as usize + x] = pixel);
    to
}
