//! Scenes as elements.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use guipui::animation::Animated;
use guipui::element::{self, Element};
use guipui::geometry::Size;
use guipui::paint::brought::Brought;
use guipui_wgpu::draws::{self, Draws, Gpu, Place};

use crate::frame::{Frame, Recording};
use crate::painter::paint;
use crate::sheet::{Cell, sprite};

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

/// The same one, and not one that looks the same.
impl PartialEq for Shared {
    fn eq(&self, other: &Shared) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Shared {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let recording = {
            let mut held = self.held();
            // One that's on a sheet as well is drawn for how large it is as an element.
            if !place.inside || held.size == Size::ZERO {
                (held.size, held.scale) = (size_of_place(place), place.scale / place.zoom);
            }
            held.recording.clone()
        };
        paint(gpu, place, &recording, false);
        false
    }
}

pub(crate) fn size_of_place(place: &Place) -> Size {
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
        Scene { brought: draws::brought(shared.clone()), shared }
    }
}

/// The same one, and not one that looks the same.
impl PartialEq for Scene {
    fn eq(&self, other: &Scene) -> bool {
        self.brought == other.brought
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

/// For `Sheet::shown`, and `guipui::element::brought`.
impl From<&Scene> for Brought {
    fn from(scene: &Scene) -> Brought {
        scene.brought.clone()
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
    followed: Mutex<Vec<Animated>>,
}

impl<Deps: PartialEq> PartialEq for Once<Deps> {
    fn eq(&self, other: &Once<Deps>) -> bool {
        std::ptr::fn_addr_eq(self.draw, other.draw) && self.deps == other.deps
    }
}

impl<Deps> Once<Deps> {
    fn followed(&self) -> MutexGuard<'_, Vec<Animated>> {
        self.followed.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<Deps: Send + Sync + 'static> Draws for Once<Deps> {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let mut frame = Frame::new(size_of_place(place), place.scale / place.zoom).timed(place.time, 0.0);
        (self.draw)(&mut frame, &self.deps);
        frame.paint(gpu, place);
        *self.followed() = std::mem::take(&mut frame.followed);
        frame.goes_on()
    }

    fn drawn_from(&self) -> u64 {
        let mut from = DefaultHasher::new();
        self.followed().iter().for_each(|number| number.get().to_bits().hash(&mut from));
        from.finish()
    }
}

/// As `drawn`, to show somewhere else than in an element, as with `Sheet::shown`.
pub fn brought<Deps: PartialEq + Send + Sync + 'static>(deps: Deps, draw: fn(&mut Frame, &Deps)) -> Brought {
    draws::brought(Once { deps, draw, followed: Mutex::default() })
}

/// An element that `draw` draws, as large as it can be, again whenever `deps` or its size aren't what they were. `draw`
/// can't capture anything, so whatever it shows must come through them.
pub fn drawn<M: Clone, Deps: PartialEq + Send + Sync + 'static>(deps: Deps, draw: fn(&mut Frame, &Deps)) -> Element<M> {
    element::brought(&brought(deps, draw)).fill()
}

fn draw_icon(frame: &mut Frame, cell: &Cell) {
    let (size, own) = (frame.size(), cell.size());
    let times = (size.width / own.x).min(size.height / own.y);
    frame.draw(sprite(cell, (size.width * 0.5, size.height * 0.5)).scaled(times));
}

/// A cell in the interface, as large as it fits, from the sheet that the scenes have on the GPU.
pub fn icon<M: Clone>(cell: &Cell) -> Element<M> {
    drawn(cell.clone(), draw_icon)
}
