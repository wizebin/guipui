//! A picture that's drawn in as things happen, and keeps what it has.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use guipui::geometry::Size;
use guipui::paint::picture::Picture;
use guipui_wgpu::draws::{Draws, Gpu, Place, picture};

use crate::frame::{Frame, Recording};
use crate::painter::paint;
use crate::sheet::Sheet;

/// With more corners than this, what's next goes in another, as the GPU takes only so much at once.
const MANY: usize = 1 << 16;

/// What's yet to be drawn in it.
#[derive(Clone, Default)]
struct Waiting(Arc<Mutex<Vec<Recording>>>);

impl Waiting {
    fn held(&self) -> MutexGuard<'_, Vec<Recording>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The same one, and not one that looks the same.
impl PartialEq for Waiting {
    fn eq(&self, other: &Waiting) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Waiting {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let mut waiting = std::mem::take(&mut *self.held());
        if waiting.is_empty() && place.fresh {
            waiting.push(Recording::default());
        }
        for (at, recording) in waiting.iter().enumerate() {
            paint(gpu, place, recording, at > 0 || !place.fresh);
        }
        false
    }

    fn keeps(&self) -> bool {
        true
    }
}

/// For trails, what's left behind and drawing programs: each thing is drawn in it once, however much there is by then. Draw
/// its `sheet` in a scene to show it, or give it to `guipui::element::picture`.
///
/// It's only on the GPU, and only in the first window that shows it, so use one for each. It's empty again if the GPU is
/// reset. Keep what was drawn in it if it can't be lost. What's drawn while nothing shows it waits in memory.
#[derive(Clone)]
pub struct Paper {
    waiting: Waiting,
    picture: Picture,
    sheet: Sheet,
    size: Size,
}

impl Paper {
    /// In pixels, with nothing in it.
    pub fn new(wide: u32, tall: u32) -> Paper {
        let waiting = Waiting::default();
        let (wide, tall) = (wide.max(1), tall.max(1));
        let size = Size::new(wide as f32, tall as f32);
        let picture = picture(waiting.clone()).sized(size);
        let sheet = Sheet::shown(picture.clone(), wide, tall);
        Paper { waiting, picture, sheet, size }
    }

    /// Over what's in it. A `background` covers all of that, and a transparent one leaves nothing.
    pub fn draw(&self, draw: impl FnOnce(&mut Frame)) {
        let mut frame = Frame::new(self.size, 1.0);
        draw(&mut frame);
        let mut waiting = self.waiting.held();
        if frame.recording.background.is_some() {
            waiting.clear();
        }
        match waiting.last_mut().filter(|last| last.vertices.len() < MANY) {
            Some(last) => last.append(frame.recording),
            None => waiting.push(frame.recording),
        }
        drop(waiting);
        self.picture.changed();
    }

    /// As it is whenever it's shown.
    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }
}

/// To show it anywhere else than in a scene.
impl From<&Paper> for Picture {
    fn from(paper: &Paper) -> Picture {
        paper.picture.clone()
    }
}
