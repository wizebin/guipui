//! What one draws shown within what another does, as a screen in a scene.

use std::collections::HashMap;

use guipui::paint::brought::{Brought, Unheld};

use crate::draws::{Gpu, Held, Key, Moment, Place, Shared, Target, fitted, texture};

#[derive(Default)]
pub(super) struct Pictures(HashMap<Key, Inside>);

struct Inside {
    brought: Unheld,
    /// None while it's being drawn.
    target: Option<Target>,
    /// The frame it was last drawn in.
    time: f32,
    /// As it was the last time, for one that shows itself, as nothing can be drawn with what it's drawn on.
    last: Option<wgpu::TextureView>,
}

impl Pictures {
    /// Has whoever shows one that draws from something else by now be drawn again.
    pub fn stir(&mut self) {
        for inside in self.0.values_mut() {
            let (Some(brought), Some(target)) = (inside.brought.held(), &mut inside.target) else { continue };
            let from = brought.what::<Held>().map_or(0, |held| held.draws.drawn_from());
            if from != target.from {
                target.from = from;
                brought.changed();
            }
        }
    }

    /// Lets go of what nothing shows, but for what can't be drawn again.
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
            let keeps = |brought: Brought| brought.what::<Held>().is_some_and(|held| held.draws.keeps());
            inside.brought.held().is_some_and(|brought| shown.contains(key) || keeps(brought))
        });
    }
}

impl Gpu<'_> {
    /// Has what's being drawn be drawn again once this has changed.
    pub fn follow(&self, brought: &Brought) {
        if let Some(own) = self.own {
            brought.shown_in(own);
        }
    }

    /// What another draws, as a picture this many pixels wide and tall, for one that shows it within its own: a screen in a
    /// scene. `place` is where the one that asks is drawn. It's drawn first if it has to be, so ask before borrowing what it
    /// may need of `shared`. Whoever asked is drawn again when it changes, and for as long as it moves. One that asks for
    /// itself has what it last was. Where the GPU has nothing that large, it's smaller.
    pub fn picture(&self, brought: &Brought, asked: (u32, u32), place: &Place) -> wgpu::TextureView {
        let pixels = fitted(asked, self.device.limits().max_texture_dimension_2d);
        let key = (brought.id(), pixels);
        self.follow(brought);
        self.inside.borrow_mut().push(key);
        let mut pictures = self.shared(|_, _| Pictures::default());
        let fresh = !pictures.0.contains_key(&key);
        let inside = pictures.0.entry(key).or_insert_with(|| Inside {
            brought: brought.unheld(),
            target: Some(Target::new(self.device, key, pixels)),
            time: place.time,
            last: None,
        });
        let Some(mut target) = inside.target.take() else {
            return inside.last.get_or_insert_with(|| texture(self.device, pixels)).clone();
        };
        let had = std::mem::replace(&mut inside.time, place.time);
        drop(pictures);

        // What moves does so once in a frame, however many ask for it.
        let drew = (fresh || had != place.time || target.revision != brought.revision()) && {
            let scale = pixels.0.max(pixels.1) as f32 / asked.0.max(asked.1).max(1) as f32;
            let Place { seconds, time, .. } = *place;
            let moment = Moment { scale, zoom: scale, seconds, time, fresh, inside: true };
            target.refresh(brought, (self.device, self.queue, self.shared), moment)
        };
        self.moves.set(self.moves.get() || target.moves);
        let view = target.view.clone();
        if let Some(inside) = self.shared(|_, _| Pictures::default()).0.get_mut(&key) {
            inside.target = Some(target);
            if let Some(last) = inside.last.as_ref().filter(|_| drew) {
                self.copy(&view, last);
            }
        }
        view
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
    use guipui::paint::brought::Brought;

    use super::with_pictures;
    use crate::draws::{Draws, Gpu, Place, Shared, brought};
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
        let (still, kept) = (brought(Still(false)), brought(Still(true)));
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
        let ask = |what: &Brought, side: u32| drop(gpu.picture(what, (side, side), &Place::new(&view, 1, 1, 1.0)));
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
