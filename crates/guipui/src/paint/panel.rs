//! A part of the page that's a picture, to show on something in a scene and use there.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::geometry::{Rect, Size};
use crate::paint::display::DrawCommand;
use crate::paint::picture::Picture;
use crate::text::fonts::Fonts;

const SHARP: f32 = 2.0;
const LARGEST: f32 = 8192.0;

/// What's in it now.
#[derive(Clone, Default)]
pub struct Shown {
    pub commands: Arc<Vec<DrawCommand>>,
    pub fonts: Option<Fonts>,
    /// Of what it's measured with, which changes as a font comes.
    revision: u64,
    /// The interface it's from, as another may have taken it over.
    by: u64,
}

struct Screen {
    size: Size,
    sharp: f32,
    shown: Mutex<Shown>,
}

/// Only a clone of it is the same one.
impl PartialEq for Screen {
    fn eq(&self, _: &Screen) -> bool {
        false
    }
}

/// A `Picture` of what's in `guipui::element::panel`, for a model or a sprite to show. Keep it, as you would a `Canvas`. A
/// clone is the same one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel(Picture);

impl From<&Panel> for Picture {
    fn from(panel: &Panel) -> Picture {
        panel.0.clone()
    }
}

impl Panel {
    /// As large as this to what's in it, with two pixels to each of its units.
    pub fn new(width: u32, height: u32) -> Panel {
        Panel::made(Size::new(width.max(1) as f32, height.max(1) as f32), SHARP)
    }

    /// With this many pixels to each of its units: more where it's seen from near. It makes another, so ask before it's used.
    pub fn sharp(self, pixels: f32) -> Panel {
        Panel::made(self.size(), pixels)
    }

    fn made(size: Size, sharp: f32) -> Panel {
        let sharp = sharp.clamp(0.1, (LARGEST / size.width.max(size.height)).max(0.1));
        let pixels = Size::new((size.width * sharp).ceil(), (size.height * sharp).ceil());
        Panel(Picture::new(Screen { size, sharp, shown: Mutex::default() }).sized(pixels))
    }

    /// The one that this is a picture of.
    pub fn of(picture: &Picture) -> Option<Panel> {
        picture.what::<Screen>().map(|_| Panel(picture.clone()))
    }

    fn screen(&self) -> &Screen {
        self.0.what().expect("a panel is only made of a screen")
    }

    fn held(&self) -> MutexGuard<'_, Shown> {
        self.screen().shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn id(&self) -> u64 {
        self.0.id()
    }

    /// In its own units.
    pub fn size(&self) -> Size {
        self.screen().size
    }

    /// How many pixels there are to each of those.
    pub fn scale(&self) -> f32 {
        self.screen().sharp
    }

    /// What to draw, for a renderer.
    pub fn shown(&self) -> Shown {
        self.held().clone()
    }

    pub(crate) fn room(&self) -> Rect {
        let Size { width, height } = self.size();
        Rect::new(0.0, 0.0, width, height)
    }

    /// Whatever shows it is only drawn again if this differs from what it had.
    pub(crate) fn show(&self, commands: Vec<DrawCommand>, fonts: Option<&Fonts>, revision: u64, by: u64) {
        let mut shown = self.held();
        shown.by = by;
        if *shown.commands == commands && shown.revision == revision {
            return;
        }
        *shown = Shown { commands: Arc::new(commands), fonts: fonts.cloned(), revision, by };
        drop(shown);
        self.0.changed();
    }

    fn leave(&self, by: u64) {
        if self.held().by == by {
            self.show(Vec::new(), None, 0, 0);
        }
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// The panels that an interface has something on. They're cleared as it lets go of them, as one that shows itself would
/// otherwise keep itself.
pub(crate) struct Mounts {
    pub by: u64,
    all: Vec<Panel>,
}

impl Default for Mounts {
    fn default() -> Mounts {
        Mounts { by: NEXT.fetch_add(1, Ordering::Relaxed), all: Vec::new() }
    }
}

impl Mounts {
    pub fn all(&self) -> &[Panel] {
        &self.all
    }

    pub fn become_these(&mut self, panels: Vec<Panel>) {
        for left in std::mem::replace(&mut self.all, panels) {
            if !self.all.contains(&left) {
                left.leave(self.by);
            }
        }
    }
}

impl Drop for Mounts {
    fn drop(&mut self) {
        self.become_these(Vec::new());
    }
}
