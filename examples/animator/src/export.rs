#[cfg(not(target_arch = "wasm32"))]
pub mod disk;
#[cfg(not(target_arch = "wasm32"))]
mod ffmpeg;
pub mod gif;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_arch = "wasm32"))]
mod video;
#[cfg(windows)]
mod windows;
#[cfg(any(windows, test))]
mod yuv;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use guipui::file::File;

use crate::document::Document;
use crate::raster::{Flat, Pixel};
use crate::resample::resized;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub enum Kind {
    Mp4,
    Mov,
    Gif,
}

impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Mp4 => "mp4",
            Kind::Mov => "mov",
            Kind::Gif => "gif",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Mp4 => "MP4 video",
            Kind::Mov => "QuickTime movie",
            Kind::Gif => "Animated GIF",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Order {
    pub document: Arc<Document>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub kind: Kind,
    pub percent: u32,
    pub file: File,
}

#[derive(Debug, Default)]
pub struct Watch {
    cancelled: AtomicBool,
    thousandths: AtomicU32,
}

impl Watch {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn progress(&self) -> f32 {
        self.thousandths.load(Ordering::Relaxed) as f32 / 1000.0
    }

    fn reached(&self, done: u64, total: u64) -> Result<(), Stopped> {
        self.thousandths.store((done * 1000 / total.max(1)) as u32, Ordering::Relaxed);
        if self.cancelled.load(Ordering::Relaxed) { Err(Stopped::Cancelled) } else { Ok(()) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stopped {
    Cancelled,
    Failed(String),
}

impl From<String> for Stopped {
    fn from(reason: String) -> Stopped {
        Stopped::Failed(reason)
    }
}

pub fn exported_size(document: &Document, kind: Kind, percent: u32) -> (u32, u32) {
    let share = |side: u32| (side * percent / 100).max(1);
    let (width, height) = (share(document.size.width), share(document.size.height));
    match kind {
        Kind::Gif => (width, height),
        // H.264 keeps one colour for every two by two pixels.
        Kind::Mp4 | Kind::Mov => (width.next_multiple_of(2), height.next_multiple_of(2)),
    }
}

fn picture(document: &Document, frame: usize, percent: u32, behind: Pixel) -> Flat {
    let flat = document.flatten(frame, behind);
    match percent {
        100 => flat,
        _ => resized(&flat, (flat.width * percent / 100).max(1), (flat.height * percent / 100).max(1)),
    }
}

#[cfg(test)]
mod tests;
