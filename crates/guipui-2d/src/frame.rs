//! What's drawn, from the back to the front.

use std::sync::Arc;

use guipui::animation::Animated;
use guipui::geometry::{Rect, Size};
use guipui::paint::Color;
use guipui_wgpu::draws::{Gpu, Place};

use crate::camera::Camera;
use crate::kept::Placed;
use crate::material::Material;
use crate::painter::paint;
use crate::raw::{Around, Raw};
use crate::sheet::{Pixels, Sheet};
use crate::vertex::Vertex;

/// Anything that can be drawn in a scene, as a part of a game of your own.
pub trait Draw {
    fn draw(&self, frame: &mut Frame);
}

impl<What: Draw + ?Sized> Draw for &What {
    fn draw(&self, frame: &mut Frame) {
        (**self).draw(frame);
    }
}

#[derive(Clone, Debug)]
pub(crate) enum What {
    /// These places among the indices.
    Mesh {
        pixels: Option<Arc<Pixels>>,
        from: u32,
        to: u32,
    },
    Kept(Placed),
    Raw(Raw),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct State {
    pub layer: i32,
    /// None is whatever it's drawn with, as in a `Kept`.
    pub camera: Option<usize>,
    pub clip: Option<usize>,
    pub material: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Clip {
    pub area: Rect,
    pub camera: Option<usize>,
    pub within: Option<usize>,
}

/// All that was drawn in a frame, as plain data.
#[derive(Clone, Debug, Default)]
pub(crate) struct Recording {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub calls: Vec<(State, What)>,
    pub cameras: Vec<Camera>,
    pub clips: Vec<Clip>,
    pub materials: Vec<Material>,
    pub background: Option<Color>,
    /// The sheets that something else draws.
    pub shown: Vec<Arc<Pixels>>,
}

impl Recording {
    /// Puts all of another in front of what's here.
    pub fn append(&mut self, mut other: Recording) {
        let layers = |recording: &Recording| {
            let layers = recording.calls.iter().map(|(state, _)| state.layer);
            layers.clone().min().zip(layers.max())
        };
        let over = layers(self).zip(layers(&other)).map_or(0, |((_, high), (low, _))| high.saturating_sub(low));
        let (corners, indices) = (self.vertices.len() as u32, self.indices.len() as u32);
        let (cameras, clips, materials) = (self.cameras.len(), self.clips.len(), self.materials.len());
        for (state, what) in &mut other.calls {
            state.layer = state.layer.saturating_add(over);
            state.camera = state.camera.map(|at| at + cameras);
            state.clip = state.clip.map(|at| at + clips);
            state.material = state.material.map(|at| at + materials);
            if let What::Mesh { from, to, .. } = what {
                (*from, *to) = (*from + indices, *to + indices);
            }
        }
        for clip in &mut other.clips {
            clip.camera = clip.camera.map(|at| at + cameras);
            clip.within = clip.within.map(|at| at + clips);
        }
        self.vertices.append(&mut other.vertices);
        self.indices.extend(other.indices.iter().map(|at| at + corners));
        self.calls.append(&mut other.calls);
        self.cameras.append(&mut other.cameras);
        self.clips.append(&mut other.clips);
        self.materials.append(&mut other.materials);
        other.shown.iter().for_each(|pixels| self.shows(pixels));
    }

    fn shows(&mut self, pixels: &Arc<Pixels>) {
        if pixels.shown().is_some() && !self.shown.iter().any(|shown| shown.id == pixels.id) {
            self.shown.push(pixels.clone());
        }
    }
}

/// What to draw things in. What's drawn later is in front. It keeps what it's told, and the GPU has it once the frame is
/// whole.
#[derive(Debug)]
pub struct Frame {
    pub(crate) recording: Recording,
    state: State,
    size: Size,
    scale: f32,
    time: f32,
    ahead: f32,
    again: bool,
    pub(crate) followed: Vec<Animated>,
}

impl Frame {
    /// For an element of this size, with this many of the screen's pixels to each of its own. `Live`, `Scene` and `drawn`
    /// make one for you.
    pub fn new(size: Size, scale: f32) -> Frame {
        let state = State { layer: 0, camera: None, clip: None, material: None };
        Frame {
            recording: Recording::default(),
            state,
            size,
            scale,
            time: 0.0,
            ahead: 0.0,
            again: false,
            followed: Vec::new(),
        }
    }

    /// At this many seconds, this far of the way to the next step.
    pub fn timed(self, time: f32, ahead: f32) -> Frame {
        Frame { time, ahead, ..self }
    }

    pub fn draw(&mut self, what: impl Draw) {
        what.draw(self);
    }

    /// The colour behind everything. Without it, what's behind the element shows.
    pub fn background(&mut self, color: Color) {
        self.recording.background = Some(color);
    }

    /// What's drawn from here on is seen by this.
    pub fn camera(&mut self, camera: Camera) {
        self.recording.cameras.push(camera);
        self.state.camera = Some(self.recording.cameras.len() - 1);
    }

    /// What's drawn from here on is in front of all in lower layers, whenever that's drawn. They begin at 0.
    pub fn layer(&mut self, layer: i32) {
        self.state.layer = layer;
    }

    /// Nothing that's drawn in here shows outside of this area of the scene. Under a turned camera it's the upright box
    /// around it.
    pub fn clipped(&mut self, area: Rect, draw: impl FnOnce(&mut Frame)) {
        let (camera, within) = (self.state.camera, self.state.clip);
        self.recording.clips.push(Clip { area, camera, within });
        self.state.clip = Some(self.recording.clips.len() - 1);
        draw(self);
        self.state.clip = within;
    }

    /// Draws what's in here with a program of your own, as water or leaves that sway. What's `Kept` can be drawn with one too.
    pub fn with(&mut self, material: Material, draw: impl FnOnce(&mut Frame)) {
        material.picture.iter().for_each(|pixels| self.recording.shows(pixels));
        let around = self.state.material;
        self.recording.materials.push(material);
        self.state.material = Some(self.recording.materials.len() - 1);
        draw(self);
        self.state.material = around;
    }

    /// Has a sheet that's `shown` drawn for a `raw` that reads it. Drawing with one does so too.
    pub fn shows(&mut self, sheet: &Sheet) {
        self.recording.shows(sheet.pixels());
    }

    /// Draws with wgpu itself, between what's before it and after it. All of a scene goes to the GPU at once, so what two of
    /// these write into one buffer is what the last wrote: give each a buffer of its own, or a part of one.
    pub fn raw(&mut self, draw: impl Fn(&Gpu, &mut wgpu::RenderPass, &mut Around) + Send + Sync + 'static) {
        self.recording.calls.push((self.state, What::Raw(Raw::new(draw))));
    }

    /// How large the element is, in the interface's pixels.
    pub fn size(&self) -> Size {
        self.size
    }

    /// How many of the screen's pixels there are to each of the interface's.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// In seconds, for what goes round and round. In a `Live` it stops while that does.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// How far it is to the next step of a `Live`, from 0 to 1. Drawing what moves that far between where it was and where
    /// it is has it smooth on a screen that's faster than the steps.
    pub fn ahead(&self) -> f32 {
        self.ahead
    }

    /// Has a `drawn` element drawn again in the next frame, for one that moves.
    pub fn again(&mut self) {
        self.again = true;
    }

    /// Where it is, and has a `drawn` element drawn again for as long as it moves, and whenever it sets off. A kept
    /// `Scene` is only drawn when it's told to, so there it's no more than `get`.
    pub fn follow(&mut self, number: &Animated) -> f32 {
        self.followed.push(number.clone());
        number.get()
    }

    pub(crate) fn goes_on(&self) -> bool {
        self.again
    }

    /// Draws all of this now, for one that isn't in an element of ours. Not from within `raw`, where this is at work already.
    pub fn paint(&self, gpu: &Gpu, place: &Place) {
        paint(gpu, place, &self.recording, false);
    }

    pub(crate) fn quad(&mut self, pixels: Option<&Arc<Pixels>>, corners: [Vertex; 4]) {
        self.mesh(pixels, corners, [0, 1, 2, 0, 2, 3]);
    }

    pub(crate) fn mesh(
        &mut self,
        pixels: Option<&Arc<Pixels>>,
        vertices: impl IntoIterator<Item = Vertex>,
        indices: impl IntoIterator<Item = u32>,
    ) {
        let recording = &mut self.recording;
        pixels.iter().for_each(|pixels| recording.shows(pixels));
        let (first, from) = (recording.vertices.len() as u32, recording.indices.len() as u32);
        recording.vertices.extend(vertices);
        recording.indices.extend(indices.into_iter().map(|at| at + first));
        let end = recording.indices.len() as u32;
        if let Some((state, What::Mesh { pixels: had, to, .. })) = recording.calls.last_mut()
            && *state == self.state
            && joins(had, pixels)
        {
            *to = end;
            if had.is_none() {
                *had = pixels.cloned();
            }
            return;
        }
        recording.calls.push((self.state, What::Mesh { pixels: pixels.cloned(), from, to: end }));
    }

    pub(crate) fn kept(&mut self, placed: Placed) {
        placed.kept.0.recording.shown.iter().for_each(|pixels| self.recording.shows(pixels));
        self.recording.calls.push((self.state, What::Kept(placed)));
    }
}

/// Whether they can be drawn at once. What has no picture can go with any.
pub(crate) fn joins(one: &Option<Arc<Pixels>>, other: Option<&Arc<Pixels>>) -> bool {
    one.as_ref().zip(other).is_none_or(|(one, other)| one.id == other.id)
}
