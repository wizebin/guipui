use std::sync::Arc;

use guipui::geometry::Rect;
use guipui::paint::Color;
use guipui::paint::canvas::Painter;

use crate::platform::at_once;
use crate::treemap::{Cushion, Treemap};

const THREADS: usize = 8;
const LIGHT: [f32; 3] = [-0.42, -0.56, 0.714];
const AMBIENT: f32 = 0.42;
const DIFFUSE: f32 = 0.68;

#[derive(Clone)]
pub struct Shading {
    pub map: Arc<Treemap>,
    pub colors: Arc<Vec<[f32; 3]>>,
    pub gap: Color,
    pub frames: [Color; 2],
}

impl PartialEq for Shading {
    fn eq(&self, other: &Shading) -> bool {
        Arc::ptr_eq(&self.map, &other.map)
            && Arc::ptr_eq(&self.colors, &other.colors)
            && self.gap == other.gap
            && self.frames == other.frames
    }
}

fn bytes(color: Color) -> [u8; 4] {
    [color.red, color.green, color.blue, 1.0].map(|channel| (channel * 255.0).round() as u8)
}

struct Pixels {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

struct Band<'a> {
    pixels: &'a mut [[u8; 4]],
    width: usize,
    top: usize,
    height: usize,
    scale: f32,
}

impl Band<'_> {
    fn reach(&self, rect: &Rect) -> Option<Pixels> {
        let place = |along: f32| (along * self.scale).round().max(0.0) as usize;
        let reach = Pixels {
            left: place(rect.x),
            top: place(rect.y).max(self.top),
            right: place(rect.right()).min(self.width),
            bottom: place(rect.bottom()).min(self.top + self.height),
        };
        (reach.left < reach.right && reach.top < reach.bottom).then_some(reach)
    }

    fn row(&mut self, reach: &Pixels, y: usize) -> &mut [[u8; 4]] {
        let start = (y - self.top) * self.width;
        &mut self.pixels[start + reach.left..start + reach.right]
    }

    fn fill(&mut self, rect: &Rect, color: [u8; 4]) {
        let Some(reach) = self.reach(rect) else { return };
        for y in reach.top..reach.bottom {
            self.row(&reach, y).fill(color);
        }
    }

    fn cushion(&mut self, rect: &Rect, cushion: &Cushion, color: [f32; 3]) {
        let Some(reach) = self.reach(rect) else { return };
        let step = 1.0 / self.scale;
        let color = color.map(|channel| channel * 255.0);
        for y in reach.top..reach.bottom {
            let down = (y as f32 + 0.5) * step;
            let lean_down = -(cushion.linear.y + 2.0 * cushion.square.y * down);
            let from_down = lean_down * LIGHT[1] + LIGHT[2];
            let squared_down = lean_down * lean_down + 1.0;
            let left = reach.left;
            for (along, pixel) in self.row(&reach, y).iter_mut().enumerate() {
                let across = ((left + along) as f32 + 0.5) * step;
                let lean = -(cushion.linear.x + 2.0 * cushion.square.x * across);
                let facing = (lean * LIGHT[0] + from_down) / (lean * lean + squared_down).sqrt();
                let light = AMBIENT + DIFFUSE * (0.5 + 0.5 * facing);
                *pixel = [
                    (color[0] * light).min(255.0) as u8,
                    (color[1] * light).min(255.0) as u8,
                    (color[2] * light).min(255.0) as u8,
                    255,
                ];
            }
        }
    }
}

pub fn shade(painter: &mut Painter, shading: &Shading) {
    let scale = painter.scale();
    let picture = painter.pixels();
    let (width, height) = (picture.width as usize, picture.height as usize);
    if width == 0 || height == 0 {
        return;
    }
    let rows = height.div_ceil(THREADS);
    let parts = picture.data.as_chunks_mut::<4>().0.chunks_mut(rows * width).enumerate();
    let bands = parts.map(|(index, pixels)| {
        let height = pixels.len() / width;
        Band { pixels, width, top: index * rows, height, scale }
    });
    at_once(bands, |band| shade_band(band, shading));
}

fn shade_band(mut band: Band, shading: &Shading) {
    band.pixels.fill(bytes(shading.gap));
    for frame in &shading.map.frames {
        let color = shading.frames[(frame.depth - 1).min(shading.frames.len() - 1)];
        let Rect { x, y, width, height } = frame.rect;
        let edge = 0.5;
        let inner = Rect::new(x + edge, y + edge, width - edge * 2.0, height - edge * 2.0);
        band.fill(&inner, bytes(color));
    }
    for (tile, color) in shading.map.tiles.iter().zip(shading.colors.iter()) {
        band.cushion(&tile.rect, &tile.cushion, *color);
    }
}
