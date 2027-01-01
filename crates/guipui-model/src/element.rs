//! A model as an element.

use std::sync::Arc;

use guipui::element::Element;
use guipui::paint::picture::Picture;
use guipui_wgpu::draws::{self, Draws, Gpu, Place, drawn_by};

use crate::model::Model;
use crate::stage::View;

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

impl Draws for Shown {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let Shown { model, clip, view } = self;
        let clip = clip.and_then(|at| Some((at, model.clips().get(at)?.seconds))).filter(|(_, long)| *long > 0.0);
        let pose = clip.map(|(at, long)| model.pose(at, place.time % long));
        view.draw(gpu, place, model, pose.as_ref().unwrap_or(model.rest()));
        clip.is_some()
    }
}

/// As `model`, to show somewhere else than in an element, as on a screen in a scene of guipui-2d with its `Sheet::shown`.
pub fn picture(model: &Arc<Model>, clip: Option<usize>, view: View) -> Picture {
    draws::picture(Shown { model: model.clone(), clip, view })
}

/// A model by itself, as large as fits, playing one of its clips over and over if you say which. Any number of these share
/// what they need of the GPU, and one that plays nothing is drawn only when it changes. For more than this, draw a `Scene`.
pub fn model<M: Clone>(model: &Arc<Model>, clip: Option<usize>, view: View) -> Element<M> {
    drawn_by(Shown { model: model.clone(), clip, view })
}
