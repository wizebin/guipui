//! A model as an element, with nothing to register.

use std::sync::Arc;

use guipui::element::Element;
use guipui_wgpu::draws::{FORMAT, Gpu, Place, raw};

use crate::model::Model;
use crate::stage::{Stage, View};

struct Shown {
    model: Arc<Model>,
    clip: Option<usize>,
    view: View,
}

impl PartialEq for Shown {
    fn eq(&self, other: &Shown) -> bool {
        Arc::ptr_eq(&self.model, &other.model) && self.clip == other.clip && self.view == other.view
    }
}

/// A `Stage` that's shared by nothing but these, as another may have other samples.
struct Own(Stage);

fn draw(shown: &Shown, gpu: &Gpu, place: &Place) -> bool {
    let Shown { model, clip, view } = shown;
    let clip = clip.and_then(|at| Some((at, model.clips().get(at)?.seconds))).filter(|(_, long)| *long > 0.0);
    let pose = clip.map(|(at, long)| model.pose(at, place.time % long));
    let mut stage = gpu.shared(|device, queue| Own(Stage::new(device, queue, FORMAT)));
    let size = (place.width, place.height);
    stage.0.draw(place.target, size, model, pose.as_ref().unwrap_or(model.rest()), view);
    clip.is_some()
}

/// A model by itself, as large as fits, playing one of its clips over and over if you say which. Any number of these share
/// what they need of the GPU, and one that plays nothing is drawn only when it changes. For more than this, draw a `Scene`.
pub fn model<M: Clone>(model: &Arc<Model>, clip: Option<usize>, view: View) -> Element<M> {
    raw(Shown { model: model.clone(), clip, view }, draw)
}
