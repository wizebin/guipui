use std::cell::RefCell;

use guipui::geometry::Rect;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageId, ImageSource, snap};
use guipui_wgpu::Renderer;

use crate::{VIEWPORT_FORMAT, Viewport, ViewportFrame};

pub struct Shown {
    pub id: ImageId,
    viewport: Box<dyn Viewport>,
    target: Option<(wgpu::TextureView, u32, u32)>,
    new_device: bool,
}

impl Shown {
    pub fn new(id: ImageId, viewport: Box<dyn Viewport>) -> Shown {
        Shown { id, viewport, target: None, new_device: true }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn forget(&mut self) {
        self.target = None;
        self.new_device = true;
    }

    /// Draws it if it's among these commands, and says whether it goes on.
    pub fn draw(&mut self, renderer: &mut Renderer, commands: &[DrawCommand], scale: f32, seconds: f32) -> bool {
        let shows = |command: &DrawCommand| match command {
            DrawCommand::Image { rect, source: ImageSource::Texture { id, .. }, .. } if *id == self.id => Some(*rect),
            _ => None,
        };
        commands.iter().find_map(shows).is_some_and(|rect| self.draw_at(renderer, &rect, scale, seconds))
    }

    fn draw_at(&mut self, renderer: &mut Renderer, rect: &Rect, scale: f32, seconds: f32) -> bool {
        let sharpness = self.viewport.sharpness().clamp(0.1, 1.0);
        let (_, _, width, height) = snap(rect, scale);
        let [width, height] = [width, height].map(|side| (side as f32 * sharpness).round() as u32);
        let scale = scale * sharpness;
        let limit = renderer.device().limits().max_texture_dimension_2d;
        let (width, height) = (width.min(limit), height.min(limit));
        if width == 0 || height == 0 {
            return false;
        }
        let fresh = self.target.as_ref().is_none_or(|(_, wide, tall)| (*wide, *tall) != (width, height));
        if fresh {
            let texture = renderer.device().create_texture(&wgpu::TextureDescriptor {
                label: Some("guipui viewport"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: VIEWPORT_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            renderer.set_texture(self.id, view.clone());
            self.target = Some((view, width, height));
        }
        let Some((target, ..)) = &self.target else { return false };
        let (device, queue) = (renderer.device(), renderer.queue());
        let new_device = std::mem::take(&mut self.new_device);
        let pictures = RefCell::default();
        let again = self.viewport.draw(&ViewportFrame {
            device,
            queue,
            target,
            width,
            height,
            scale,
            seconds,
            fresh,
            new_device,
            pictures: &pictures,
        });
        for (id, view) in pictures.into_inner() {
            renderer.set_texture(id, view);
        }
        again
    }
}
