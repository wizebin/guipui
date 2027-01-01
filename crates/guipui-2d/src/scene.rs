//! Scenes as elements.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use guipui::element::{self, Element};
use guipui::geometry::Size;
use guipui::paint::brought::Brought;
use guipui_wgpu::draws::{self, Draws, Gpu, Place, brought};

use crate::frame::{Frame, Recording};
use crate::painter::{Painter, paint};

#[derive(Default)]
struct Held {
    recording: Arc<Recording>,
    size: Size,
    scale: f32,
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Held>>);

impl Shared {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Draws for Shared {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let recording = {
            let mut held = self.held();
            (held.size, held.scale) = (size_of_place(place), place.scale);
            held.recording.clone()
        };
        let mut painter = gpu.shared(Painter::new);
        paint(&mut painter, gpu, place, &recording);
        false
    }
}

fn size_of_place(place: &Place) -> Size {
    Size::new(place.width as f32 / place.scale, place.height as f32 / place.scale)
}

/// A scene that an application keeps and draws in when it likes, to show with `scene`. A clone is the same one.
#[derive(Clone)]
pub struct Scene {
    shared: Shared,
    brought: Brought,
}

impl Default for Scene {
    fn default() -> Scene {
        let shared = Shared::default();
        Scene { brought: brought(shared.clone()), shared }
    }
}

impl Scene {
    /// Draws all of it again. The frame's size is what this was last shown at, and nothing before that, which a `Camera`
    /// doesn't mind.
    pub fn draw(&self, draw: impl FnOnce(&mut Frame)) {
        let (size, scale) = {
            let held = self.shared.held();
            (held.size, if held.scale > 0.0 { held.scale } else { 1.0 })
        };
        self.take(Frame::new(size, scale), draw);
    }

    pub(crate) fn take(&self, mut frame: Frame, draw: impl FnOnce(&mut Frame)) {
        draw(&mut frame);
        self.shared.held().recording = Arc::new(frame.recording);
        self.brought.changed();
    }
}

/// As large as it can be. It can be shown in many places at once. A finger that begins on it is for it, and scrolls no page
/// it's in, unless it has `.keeps_drags(false)`.
pub fn scene<M: Clone>(scene: &Scene) -> Element<M> {
    element::brought(&scene.brought).fill().keeps_drags(true)
}

struct Once<Deps> {
    deps: Deps,
    draw: fn(&mut Frame, &Deps),
}

impl<Deps: PartialEq> PartialEq for Once<Deps> {
    fn eq(&self, other: &Once<Deps>) -> bool {
        std::ptr::fn_addr_eq(self.draw, other.draw) && self.deps == other.deps
    }
}

fn draw_once<Deps: PartialEq + Send + Sync + 'static>(once: &Once<Deps>, gpu: &Gpu, place: &Place) -> bool {
    let mut frame = Frame::new(size_of_place(place), place.scale).timed(place.time, 0.0);
    (once.draw)(&mut frame, &once.deps);
    frame.paint(gpu, place);
    frame.goes_on()
}

/// An element that `draw` draws, as large as it can be, again whenever `deps` or its size aren't what they were. `draw`
/// can't capture anything, so whatever it shows must come through them.
pub fn drawn<M: Clone, Deps: PartialEq + Send + Sync + 'static>(deps: Deps, draw: fn(&mut Frame, &Deps)) -> Element<M> {
    draws::raw(Once { deps, draw }, draw_once)
}
