//! Parts of the page that are pictures, drawn as the page itself is.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use guipui::paint::Color;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageId, ImageSource, Pixmap};
use guipui::paint::panel::Panel;
use guipui::paint::picture::{Picture, Unheld};
use guipui_gpu::mesh::{Packed, TextureKey};

use crate::draws::inside::At;
use crate::draws::{FORMAT, Gpu, Seen, Shared, named, seen};
use crate::{Drawing, Groups, Renderer, Views};

/// Pictures that were given to the window's renderer, which one on a panel may show too.
#[derive(Default)]
pub(super) struct Given {
    packed: Packed,
    views: Views,
    /// Goes up with each.
    count: u64,
    /// Since panels were last looked through for them.
    fresh: HashSet<TextureKey>,
}

/// Whether what's on a panel shows any of these.
pub(super) fn uses_any(panel: &Panel, given: &HashSet<TextureKey>) -> bool {
    panel.shown().commands.iter().any(|command| {
        let DrawCommand::Image { source, .. } = command else { return false };
        match source {
            ImageSource::Texture { id, .. } => given.contains(&TextureKey::Texture(*id)),
            ImageSource::Asset { path, .. } | ImageSource::Tiled { path, .. } => {
                [TextureKey::Asset(path.clone()), TextureKey::Tiled(path.clone())].iter().any(|key| given.contains(key))
            }
            _ => false,
        }
    })
}

/// What draws all of a window's panels. They share their letters, and each has its own pictures.
struct Panels {
    renderer: Renderer,
    each: HashMap<u64, Own>,
    given: u64,
}

struct Own {
    panel: Unheld,
    views: Views,
    groups: Groups,
    /// How large the letters' texture was that its groups hold on to.
    letters: u32,
}

impl Shared {
    fn give(&self, gpu: (&wgpu::Device, &wgpu::Queue), key: TextureKey, give: impl FnOnce(&mut Given)) {
        let mut given = Gpu::new(gpu.0, gpu.1, self).shared(|_, _| Given::default());
        give(&mut given);
        given.count += 1;
        given.fresh.insert(key);
    }

    pub(crate) fn give_packed(&self, gpu: (&wgpu::Device, &wgpu::Queue), path: Arc<str>, pixels: Arc<Pixmap>) {
        self.give(gpu, TextureKey::Asset(path.clone()), |given| drop(given.packed.insert(path, pixels)));
    }

    pub(crate) fn give_view(&self, gpu: (&wgpu::Device, &wgpu::Queue), key: TextureKey, view: wgpu::TextureView) {
        self.give(gpu, key.clone(), |given| drop(given.views.insert(key, view)));
    }

    pub(crate) fn take_back(&self, gpu: (&wgpu::Device, &wgpu::Queue), id: ImageId) {
        let key = TextureKey::Texture(id);
        self.give(gpu, key.clone(), |given| drop(given.views.remove(&key)));
    }
}

impl Gpu<'_> {
    /// Pictures that were given to the window since this was last asked.
    pub(super) fn newly_given(&self) -> HashSet<TextureKey> {
        std::mem::take(&mut self.shared(|_, _| Given::default()).fresh)
    }

    pub(super) fn panel(&self, panel: &Panel, target: &wgpu::TextureView, (width, height): (u32, u32), at: &At) {
        let shown = panel.shown();
        let scale = panel.scale() * at.scale;
        for command in shown.commands.iter() {
            if let DrawCommand::Image { source: ImageSource::Picture { picture, .. }, .. } = command {
                self.follow(picture.changes());
            }
        }
        // These may be drawn with the same renderer, as one on another is, so they come first.
        let most = self.device.limits().max_texture_dimension_2d;
        let pictures: Views = seen(&shown.commands, scale, most)
            .into_iter()
            .map(|seen| {
                let key = named(seen.key());
                let Seen { picture, size, pixels } = seen;
                let sized = picture.pixels().is_some();
                let zoom = pixels.0.max(pixels.1) as f32 / size.0.max(size.1) as f32;
                let at = At { scale: if sized { 1.0 } else { scale * zoom }, zoom, inside: sized, ..*at };
                (key, self.shown_at(picture, pixels, at).view)
            })
            .collect();
        let given = self.shared(|_, _| Given::default());
        let mut panels = self.shared(|device, queue| Panels {
            renderer: Renderer::new(device.clone(), queue.clone(), FORMAT),
            each: HashMap::new(),
            given: 0,
        });
        let Panels { renderer, each, given: had } = &mut *panels;
        if *had != given.count {
            (*had, renderer.packed) = (given.count, given.packed.clone());
        }
        each.retain(|_, own| own.panel.held().is_some());
        let own = each.entry(panel.id()).or_insert_with(|| Own {
            panel: Picture::from(panel).unheld(),
            views: Views::new(),
            groups: Groups::new(),
            letters: 0,
        });
        if own.letters != renderer.letters() {
            own.groups.clear();
        }
        // Its canvases stay, so that only what was drawn on them has to be sent.
        own.views.retain(|key, _| key.is_drawn());
        own.views.extend(given.views.iter().chain(&pictures).map(|(key, view)| (key.clone(), view.clone())));
        own.groups.retain(|key, (_, bound)| key.as_ref().is_none_or(|key| own.views.get(key) == bound.as_ref()));
        drop(given);
        renderer.swap(&mut own.views, &mut own.groups);
        let fonts = shown.fonts.unwrap_or_default();
        let drawing =
            Drawing { commands: &shown.commands, fonts: &fonts, width, height, scale, clear: Some(Color::TRANSPARENT) };
        renderer.draw(target, &drawing);
        renderer.swap(&mut own.views, &mut own.groups);
        own.letters = renderer.letters();
    }
}
