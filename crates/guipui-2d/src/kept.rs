//! Things that are sent to the GPU once and drawn any number of times.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::Vec2;
use guipui::geometry::{Point, Size};

use crate::frame::{Draw, Frame, Recording};

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub(crate) struct Inner {
    pub id: u64,
    pub recording: Recording,
}

/// Things that don't change, such as the ground or some tiles of a map. Drawing it costs next to nothing however much is in
/// it. Keep it, and make another when what's in it changes.
#[derive(Clone, Debug)]
pub struct Kept(pub(crate) Arc<Inner>);

impl Kept {
    /// What's drawn here is seen by whatever camera this is later drawn with. There's no size here, and a
    /// `background` does nothing.
    pub fn new(draw: impl FnOnce(&mut Frame)) -> Kept {
        let mut frame = Frame::new(Size::ZERO, 1.0);
        draw(&mut frame);
        Kept(Arc::new(Inner { id: NEXT.fetch_add(1, Ordering::Relaxed), recording: frame.recording }))
    }

    /// Moved by this much, so that one can be in many places.
    pub fn at(&self, by: impl Into<Point>) -> Placed {
        Placed { kept: self.clone(), by: by.into().into() }
    }
}

impl Draw for Kept {
    fn draw(&self, frame: &mut Frame) {
        self.at(Point::ZERO).draw(frame);
    }
}

/// A `Kept` somewhere else than where it was made.
#[derive(Clone, Debug)]
pub struct Placed {
    pub(crate) kept: Kept,
    pub(crate) by: Vec2,
}

impl Draw for Placed {
    fn draw(&self, frame: &mut Frame) {
        if !self.kept.0.recording.calls.is_empty() {
            frame.kept(self.clone());
        }
    }
}
