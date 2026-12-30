//! Shows a frame at the same moment as the system's own views that move with it, which wgpu's own surface can't be asked to do.

use metal::foreign_types::ForeignType;
use metal::{MTLTextureType, MetalDrawable, MetalLayer};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
#[cfg(target_os = "macos")]
use objc2_app_kit::NSView as View;
use objc2_foundation::NSArray;
#[cfg(target_os = "ios")]
use objc2_ui_kit::UIView as View;
use wgpu::hal::CopyExtent;
use wgpu::hal::api::Metal;
use wgpu::hal::metal::Device;
use winit::window::Window;

#[cfg(target_os = "ios")]
use crate::phone::ios::view;
#[cfg(target_os = "macos")]
use crate::system::macos::view;

pub struct Drawable {
    drawable: MetalDrawable,
    pub texture: wgpu::Texture,
}

/// The layer that wgpu has put in the view and set up.
fn layer(view: &View) -> Option<MetalLayer> {
    // SAFETY: a view's own layer and what's in it, looked at on the main thread, and only what's a CAMetalLayer is taken for
    // one. `metal` lets go of what it's given, so that's a reference of its own.
    unsafe {
        let own: Retained<AnyObject> = msg_send![view, layer];
        let inside: Option<Retained<NSArray<AnyObject>>> = msg_send![&own, sublayers];
        let found = inside?.iter().find(|layer| msg_send![&**layer, isKindOfClass: class!(CAMetalLayer)])?;
        Some(MetalLayer::from_ptr(Retained::into_raw(found).cast()))
    }
}

/// Has wgpu's own surface be shown as usual again.
#[cfg(target_os = "macos")]
pub fn show_alone(window: &dyn Window) {
    if let Some(layer) = view(window).and_then(|view| layer(&view)).filter(|layer| layer.presents_with_transaction()) {
        layer.set_presents_with_transaction(false);
    }
}

impl Drawable {
    /// To be drawn on next. `config` is what the surface was last configured with.
    pub fn next(window: &dyn Window, config: &wgpu::SurfaceConfiguration, device: &wgpu::Device) -> Option<Drawable> {
        let layer = layer(&*view(window)?)?;
        // Configuring the surface puts it back.
        layer.set_presents_with_transaction(true);
        let drawable = layer.next_drawable()?.to_owned();
        let size = wgpu::Extent3d { width: config.width, height: config.height, depth_or_array_layers: 1 };
        let described = wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &config.view_formats,
        };
        let extent = CopyExtent { width: size.width, height: size.height, depth: 1 };
        let raw = drawable.texture().to_owned();
        // SAFETY: the layer's own texture, which is as it was configured to be and is kept by the drawable.
        let texture = unsafe {
            let texture = Device::texture_from_raw(raw, config.format, MTLTextureType::D2, 1, 1, extent);
            device.create_texture_from_hal::<Metal>(texture, &described)
        };
        Some(Drawable { drawable, texture })
    }

    /// Once it's drawn on. It's seen when the run loop has gone round, with everything the system was told of its views meanwhile.
    pub fn present(self, queue: &wgpu::Queue) {
        // SAFETY: nothing is done to wgpu's queue but to have it run one more, which is empty.
        let Some(queue) = (unsafe { queue.as_hal::<Metal>() }) else { return };
        let queue = queue.as_raw().lock();
        let after = queue.new_command_buffer();
        after.commit();
        after.wait_until_scheduled();
        self.drawable.present();
    }
}
