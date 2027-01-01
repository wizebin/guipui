//! Pictures on the surfaces of a model.

use std::sync::atomic::{AtomicU64, Ordering};

use glam::Vec3;
use guipui::paint::picture::Picture;

static MADE: AtomicU64 = AtomicU64::new(0);

/// A picture, with smaller copies of itself for when it's far. Models that share one through its `Arc` share it on the
/// GPU too.
#[derive(Clone, Debug)]
pub struct Cover {
    pub(crate) id: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Each half as large as the last. None for one that's `shown`.
    pub(crate) copies: Vec<Vec<u8>>,
    pub(crate) bumps: Option<Vec<Vec<u8>>>,
    pub(crate) sharp: bool,
    /// Some of it isn't there.
    pub(crate) holed: bool,
    cell: u32,
    pub(crate) shown: Option<Picture>,
}

fn bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

impl Cover {
    /// Red, green, blue and alpha of each pixel, from the top left. Whatever is missing is clear.
    pub fn new(width: u32, height: u32, mut pixels: Vec<u8>) -> Cover {
        let (width, height) = (width.max(1), height.max(1));
        pixels.resize(bytes(width, height), 0);
        let id = MADE.fetch_add(1, Ordering::Relaxed) + 1;
        let holed = pixels.iter().skip(3).step_by(4).any(|solid| *solid < 128);
        let picture =
            Cover { id, width, height, copies: vec![pixels], bumps: None, sharp: false, holed, cell: 1, shown: None };
        picture.copied()
    }

    /// What something else draws, as a picture this many pixels wide and tall, or as many as it has of its own: a `Canvas`, a scene, another model, or anything
    /// of `guipui_wgpu::draws`. So a screen or an easel in a scene shows it, and is kept up with it. `Scene::draw` has it
    /// drawn, and a `Stage` by itself needs `wear`. What's past its edges is as they are, and it can't be in `cells`.
    pub fn shown(what: impl Into<Picture>, width: u32, height: u32) -> Cover {
        let id = MADE.fetch_add(1, Ordering::Relaxed) + 1;
        let (width, height, shown) = (width.max(1), height.max(1), Some(what.into()));
        Cover { id, width, height, copies: Vec::new(), bumps: None, sharp: false, holed: false, cell: 1, shown }
    }

    /// Isn't there wherever it's more clear than solid. One made of pixels knows this by itself.
    pub fn holed(self) -> Cover {
        Cover { holed: true, ..self }
    }

    /// Shows each pixel as a square when it's near.
    pub fn sharp(self) -> Cover {
        Cover { sharp: true, ..self }
    }

    /// For many pictures in one, each in a square cell with sides of this many pixels, so none runs into the next as it's
    /// made smaller. A power of two is best.
    pub fn cells(self, side: u32) -> Cover {
        Cover { cell: side.max(1), ..self }.copied()
    }

    /// Which way each pixel leans, as normal maps have it: red to its right, green down it, and blue straight out.
    pub fn bumps(self, mut pixels: Vec<u8>) -> Cover {
        pixels.resize(bytes(self.width, self.height), 128);
        Cover { bumps: Some(vec![pixels]), ..self }.copied()
    }

    fn copied(mut self) -> Cover {
        // A cell of one pixel can't be made any smaller by itself.
        let most = if self.cell > 1 { self.cell } else { self.width.max(self.height) };
        let count = most.ilog2() as usize + 1;
        let fill = |copies: &mut Vec<Vec<u8>>, blend: fn([[u8; 4]; 4]) -> [u8; 4]| {
            copies.truncate(1);
            let (mut width, mut height) = (self.width, self.height);
            while copies.len() < count {
                let next = halved(&copies[copies.len() - 1], width, height, blend);
                copies.push(next);
                (width, height) = ((width / 2).max(1), (height / 2).max(1));
            }
        };
        if self.shown.is_none() {
            fill(&mut self.copies, blended_color);
        }
        if let Some(bumps) = &mut self.bumps {
            fill(bumps, blended_lean);
        }
        self
    }
}

fn halved(pixels: &[u8], width: u32, height: u32, blend: fn([[u8; 4]; 4]) -> [u8; 4]) -> Vec<u8> {
    let (pixels, _) = pixels.as_chunks::<4>();
    let at = |x: u32, y: u32| pixels[(y.min(height - 1) * width + x.min(width - 1)) as usize];
    let (wide, tall) = ((width / 2).max(1), (height / 2).max(1));
    (0..tall)
        .flat_map(|y| (0..wide).map(move |x| (x * 2, y * 2)))
        .flat_map(|(x, y)| blend([at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)]))
        .collect()
}

/// In linear light, as the eye mixes them, and by how solid each is.
fn blended_color(four: [[u8; 4]; 4]) -> [u8; 4] {
    let solid: f32 = four.iter().map(|pixel| f32::from(pixel[3])).sum();
    let channel = |place: usize| {
        let light: f32 =
            four.iter().map(|pixel| (f32::from(pixel[place]) / 255.0).powf(2.2) * f32::from(pixel[3])).sum();
        ((light / solid.max(1.0)).powf(1.0 / 2.2) * 255.0).round() as u8
    };
    [channel(0), channel(1), channel(2), (solid / 4.0).round() as u8]
}

fn blended_lean(four: [[u8; 4]; 4]) -> [u8; 4] {
    let lean: Vec3 = four
        .iter()
        .map(|pixel| Vec3::new(f32::from(pixel[0]), f32::from(pixel[1]), f32::from(pixel[2])) / 127.5 - 1.0)
        .sum();
    let [right, down, out] = lean.normalize_or(Vec3::Z).to_array().map(|part| ((part * 0.5 + 0.5) * 255.0) as u8);
    [right, down, out, 255]
}

#[cfg(test)]
mod tests {
    use super::Cover;

    #[test]
    fn cells_never_run_into_each_other() {
        let (black, white) = ([0, 0, 0, 255], [255; 4]);
        let pixels = [black; 16].into_iter().chain([white; 16]).flatten().collect();
        let picture = Cover::new(4, 8, pixels).cells(4);
        assert_eq!(picture.copies.len(), 3);
        assert_eq!(picture.copies[2], [black, white].concat());
    }

    #[test]
    fn what_is_clear_does_not_darken_what_is_not() {
        let picture = Cover::new(2, 1, vec![255, 0, 0, 255, 0, 0, 0, 0]);
        assert_eq!(picture.copies[1], [255, 0, 0, 128]);
    }
}
