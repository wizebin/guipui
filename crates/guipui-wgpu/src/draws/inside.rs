//! What one draws shown within what another does, as a screen in a scene.

use std::collections::{HashMap, HashSet};

use guipui::paint::canvas::Canvas;
use guipui::paint::image::fitted;
use guipui::paint::panel::Panel;
use guipui::paint::picture::{Changes, Picture, Unheld};
use guipui_gpu::mesh::TextureKey;

use crate::draws::panels::uses_any;
use crate::draws::{Gpu, Held, Key, Moment, Place, Shared, Target, texture};

/// What a picture looks like now.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub view: wgpu::TextureView,
    /// Goes up each time it's drawn, for what's made from it.
    pub drawn: u64,
}

/// How and when a picture is asked for, as in `Place`.
#[derive(Clone, Copy)]
pub(super) struct At {
    pub scale: f32,
    pub zoom: f32,
    pub inside: bool,
    pub seconds: f32,
    pub time: f32,
    pub frame: u64,
}

#[derive(Default)]
pub(super) struct Pictures(HashMap<Key, Inside>);

struct Inside {
    picture: Unheld,
    /// None while it's being drawn.
    target: Option<Target>,
    /// The time and frame it was last drawn in.
    when: (f32, u64),
    /// How many times it has been.
    drawn: u64,
    /// As it was the last time, for one that shows itself, as nothing can be drawn with what it's drawn on.
    last: Option<wgpu::TextureView>,
}

impl Pictures {
    /// Has whoever shows one that draws from something else by now be drawn again.
    pub fn stir(&mut self, given: &HashSet<TextureKey>) {
        for inside in self.0.values_mut() {
            let (Some(picture), Some(target)) = (inside.picture.held(), &mut inside.target) else { continue };
            if !given.is_empty() && Panel::of(&picture).is_some_and(|panel| uses_any(&panel, given)) {
                picture.changed();
            }
            let from = picture.what::<Held>().map_or(0, |held| held.draws.drawn_from());
            if from != target.from {
                target.from = from;
                picture.changed();
            }
        }
    }

    /// Lets go of what nothing shows, but for what can't be drawn again or has to be sent.
    pub fn tidy(&mut self, shown: impl IntoIterator<Item = Key>) {
        let mut shown: Vec<Key> = shown.into_iter().collect();
        let mut next = 0;
        while let Some(key) = shown.get(next) {
            let inside =
                self.0.get(key).and_then(|inside| inside.target.as_ref()).map_or(&[][..], |target| &target.inside);
            let more: Vec<Key> = inside.iter().filter(|key| !shown.contains(key)).copied().collect();
            shown.extend(more);
            next += 1;
        }
        self.0.retain(|key, inside| {
            // A canvas is sent whole if it isn't there, so one with a size of its own stays.
            let keeps = |picture: Picture| match picture.what::<Held>() {
                Some(held) => held.draws.keeps(),
                None => Canvas::of(&picture).is_some() && picture.pixels().is_some(),
            };
            inside.picture.held().is_some_and(|picture| shown.contains(key) || keeps(picture))
        });
    }
}

impl Gpu<'_> {
    /// Has what's being drawn be drawn again once this has changed.
    pub fn follow(&self, changes: &Changes) {
        if let Some(own) = self.own {
            changes.shown_in(own);
        }
    }

    /// What another draws, as a picture this many pixels wide and tall, for one that shows it within its own: a screen in a
    /// scene. `place` is where the one that asks is drawn. It's drawn first if it has to be, so ask before borrowing what it
    /// may need of `shared`. Whoever asked is drawn again when it changes, and for as long as it moves. One that asks for
    /// itself has what it last was. One with a size of its own has that, whatever is asked. Where the GPU has nothing that large,
    /// it's smaller.
    pub fn picture(&self, picture: &Picture, asked: (u32, u32), place: &Place) -> wgpu::TextureView {
        self.shown(picture, asked, place).view
    }

    /// As `picture`, and how often it was drawn.
    pub fn shown(&self, picture: &Picture, asked: (u32, u32), place: &Place) -> Shown {
        let Place { seconds, time, frame, .. } = *place;
        self.shown_at(picture, asked, At { scale: 1.0, zoom: 1.0, inside: true, seconds, time, frame })
    }

    pub(super) fn shown_at(&self, picture: &Picture, asked: (u32, u32), at: At) -> Shown {
        let At { scale, zoom, inside: within, seconds, time, frame } = at;
        let asked = picture.pixels().unwrap_or(asked);
        let pixels = fitted(asked, self.device.limits().max_texture_dimension_2d);
        let key = (picture.id(), pixels);
        self.follow(picture.changes());
        self.inside.borrow_mut().push(key);
        let mut pictures = self.shared(|_, _| Pictures::default());
        let fresh = !pictures.0.contains_key(&key);
        let inside = pictures.0.entry(key).or_insert_with(|| Inside {
            picture: picture.unheld(),
            target: Some(Target::new(self.device, key, pixels)),
            when: (time, frame),
            drawn: 0,
            last: None,
        });
        let Some(mut target) = inside.target.take() else {
            let view = inside.last.get_or_insert_with(|| texture(self.device, pixels)).clone();
            return Shown { view, drawn: inside.drawn };
        };
        let had = std::mem::replace(&mut inside.when, (time, frame));
        drop(pictures);

        // What moves does so once in a frame, however many ask for it.
        let drew = (fresh || had != (time, frame) || target.revision != picture.revision()) && {
            let fits = pixels.0.max(pixels.1) as f32 / asked.0.max(asked.1).max(1) as f32;
            let (scale, zoom) = (scale * fits, zoom * fits);
            let moment = Moment { scale, zoom, seconds, time, frame, fresh, inside: within };
            target.refresh(picture, (self.device, self.queue, self.shared), moment)
        };
        self.moves.set(self.moves.get() || target.moves);
        let mut shown = Shown { view: target.view.clone(), drawn: 0 };
        if let Some(inside) = self.shared(|_, _| Pictures::default()).0.get_mut(&key) {
            inside.target = Some(target);
            inside.drawn += u64::from(drew);
            shown.drawn = inside.drawn;
            if let Some(last) = inside.last.as_ref().filter(|_| drew) {
                self.copy(&shown.view, last);
            }
        }
        shown
    }

    fn copy(&self, from: &wgpu::TextureView, to: &wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let size = from.texture().size();
        encoder.copy_texture_to_texture(from.texture().as_image_copy(), to.texture().as_image_copy(), size);
        self.queue.submit([encoder.finish()]);
    }
}

pub(super) fn with_pictures<Out>(
    gpu: (&wgpu::Device, &wgpu::Queue, &Shared),
    act: impl FnOnce(&mut Pictures) -> Out,
) -> Out {
    act(&mut Gpu::new(gpu.0, gpu.1, gpu.2).shared(|_, _| Pictures::default()))
}

#[cfg(test)]
mod tests {
    use guipui::paint::picture::Picture;

    use super::with_pictures;
    use crate::draws::{Draws, Gpu, Place, Shared, picture};
    use crate::headless;

    #[derive(PartialEq)]
    struct Still(bool);

    impl Draws for Still {
        fn draw(&self, _gpu: &Gpu, _place: &Place) -> bool {
            false
        }

        fn keeps(&self) -> bool {
            self.0
        }
    }

    #[test]
    fn a_picture_goes_once_nothing_shows_it_unless_it_keeps_what_it_has() {
        let Some((device, queue)) = headless() else { return };
        let shared = Shared::default();
        let gpu = Gpu::new(&device, &queue, &shared);
        let (still, kept) = (picture(Still(false)), picture(Still(true)));
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d::default(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::draws::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let ask = |what: &Picture, side: u32| drop(gpu.picture(what, (side, side), &Place::new(&view, 1, 1, 1.0)));
        (1..9).for_each(|side| ask(&still, side));
        ask(&kept, 4);
        let left = |shown: &[(u64, (u32, u32))]| {
            with_pictures((&device, &queue, &shared), |pictures| {
                pictures.tidy(shown.iter().copied());
                pictures.0.len()
            })
        };
        assert_eq!((left(&[(still.id(), (3, 3))]), left(&[])), (2, 1));
        drop(kept);
        assert_eq!(left(&[]), 0);
    }
}
