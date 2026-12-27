use std::path::Path;

use crate::document::Document;
#[cfg(target_os = "macos")]
use crate::export::macos;
#[cfg(windows)]
use crate::export::windows;
use crate::export::{Kind, Stopped, Watch, ffmpeg, picture};
use crate::raster::{CLEAR, Flat};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub width: u32,
    pub height: u32,
    pub rate: u16,
}

impl Shape {
    #[cfg(any(target_os = "macos", windows))]
    pub fn bit_rate(&self) -> u32 {
        let pixels = u64::from(self.width) * u64::from(self.height) * u64::from(self.rate);
        (pixels / 4).clamp(2_000_000, 60_000_000) as u32
    }
}

pub trait Encoder {
    fn push(&mut self, frame: &Flat) -> Result<(), String>;
    fn finish(self: Box<Self>) -> Result<(), String>;
}

#[cfg(target_os = "macos")]
fn built_in(kind: Kind, path: &Path, shape: Shape) -> Option<Result<Box<dyn Encoder>, String>> {
    Some(macos::open(kind, path, shape))
}

#[cfg(windows)]
fn built_in(kind: Kind, path: &Path, shape: Shape) -> Option<Result<Box<dyn Encoder>, String>> {
    (kind == Kind::Mp4).then(|| windows::open(path, shape))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn built_in(_kind: Kind, _path: &Path, _shape: Shape) -> Option<Result<Box<dyn Encoder>, String>> {
    None
}

pub fn open(kind: Kind, path: &Path, shape: Shape) -> Result<Box<dyn Encoder>, String> {
    match built_in(kind, path, shape) {
        Some(Ok(encoder)) => Ok(encoder),
        Some(Err(reason)) => ffmpeg::open(kind, path, shape).map_err(|_| reason),
        None => ffmpeg::open(kind, path, shape),
    }
}

fn evened(flat: Flat, shape: Shape) -> Flat {
    if (flat.width, flat.height) == (shape.width, shape.height) {
        return flat;
    }
    let mut even = Flat::new(shape.width, shape.height, CLEAR);
    for y in 0..shape.height {
        for x in 0..shape.width {
            let from = y.min(flat.height - 1) * flat.width + x.min(flat.width - 1);
            even.pixels[(y * shape.width + x) as usize] = flat.pixels[from as usize];
        }
    }
    even
}

pub fn write(
    document: &Document,
    percent: u32,
    shape: Shape,
    mut encoder: Box<dyn Encoder>,
    watch: &Watch,
) -> Result<(), Stopped> {
    let total = document.ticks();
    let [red, green, blue] = document.paper;
    let mut done = 0;
    for (index, frame) in document.frames.iter().enumerate() {
        watch.reached(done, total)?;
        let flat = evened(picture(document, index, percent, [red, green, blue, 255]), shape);
        for _ in 0..frame.hold {
            watch.reached(done, total)?;
            encoder.push(&flat)?;
            done += 1;
        }
    }
    encoder.finish()?;
    Ok(())
}
