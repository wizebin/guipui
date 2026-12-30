use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "android")]
use guipui::native::Data;
use guipui::paint::image::{Pixmap, Textures};
use guipui_wgpu::Renderer;
use softbuffer::SoftBufferError;
use wgpu::util::new_instance_with_webgpu_detection;
use winit::dpi::PhysicalSize;
#[cfg(target_arch = "wasm32")]
use winit::platform::web::WindowExtWeb;
use winit::window::Window;

use crate::Frames;
#[cfg(target_os = "android")]
use crate::phone::android::{has_views, is_emulator, tell};
#[cfg(target_os = "ios")]
use crate::phone::clock;
#[cfg(target_os = "android")]
use crate::phone::views::Tell;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use crate::system::layer::Drawable;
#[cfg(target_os = "macos")]
use crate::system::layer::show_alone;
#[cfg(target_arch = "wasm32")]
use crate::web::Making;

pub type Shared = Arc<dyn Window>;

pub fn draw_next(#[cfg_attr(target_os = "ios", expect(unused_variables))] window: &dyn Window) {
    #[cfg(target_os = "ios")]
    clock::draw_next();
    #[cfg(not(target_os = "ios"))]
    window.request_redraw();
}

pub enum Screen {
    Gpu {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
        renderer: Box<Renderer>,
    },
    #[cfg(target_arch = "wasm32")]
    Waiting(Making),
    /// Let go of before another is made, as a window can only have one.
    #[cfg(not(target_arch = "wasm32"))]
    Lost,
    Cpu {
        surface: softbuffer::Surface<Shared, Shared>,
        picture: Pixmap,
        textures: Textures,
    },
}

/// What a frame is drawn on.
pub enum Frame {
    Surface(wgpu::SurfaceTexture),
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    Drawable(Drawable),
}

impl Frame {
    /// `together` is to show it at the same moment as the system's own views that move with it.
    pub fn next(
        surface: &wgpu::Surface,
        #[cfg_attr(not(any(target_os = "macos", target_os = "ios")), expect(unused_variables))]
        (window, config, device): (&dyn Window, &wgpu::SurfaceConfiguration, &wgpu::Device),
        #[cfg_attr(not(any(target_os = "macos", target_os = "ios")), expect(unused_variables))] together: bool,
    ) -> Result<Frame, wgpu::SurfaceError> {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if together {
            return Drawable::next(window, config, device).map(Frame::Drawable).ok_or(wgpu::SurfaceError::Timeout);
        }
        #[cfg(target_os = "macos")]
        show_alone(window);
        surface.get_current_texture().map(Frame::Surface)
    }

    pub fn texture(&self) -> &wgpu::Texture {
        match self {
            Frame::Surface(frame) => &frame.texture,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            Frame::Drawable(drawable) => &drawable.texture,
        }
    }

    pub fn present(
        self,
        #[cfg_attr(not(any(target_os = "macos", target_os = "ios")), expect(unused_variables))] queue: &wgpu::Queue,
    ) {
        match self {
            Frame::Surface(frame) => frame.present(),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            Frame::Drawable(drawable) => drawable.present(queue),
        }
    }
}

pub struct Graphics {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    lost: Arc<AtomicBool>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Graphics {
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    pub fn give_up(&self) {
        self.lost.store(true, Ordering::Relaxed);
    }
}

fn wanted_instance() -> wgpu::InstanceDescriptor {
    #[cfg(target_os = "android")]
    if is_emulator() {
        return wgpu::InstanceDescriptor { backends: wgpu::Backends::GL, ..Default::default() };
    }
    wgpu::InstanceDescriptor::default()
}

pub async fn first(window: &Shared) -> Option<(Graphics, wgpu::Surface<'static>)> {
    // A browser may have WebGPU, or only WebGL.
    let instance = new_instance_with_webgpu_detection(&wanted_instance()).await;
    let surface = instance.create_surface(window.clone()).ok()?;
    let wanted = wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() };
    let adapter = instance.request_adapter(&wanted).await.ok()?;
    let required_limits = if cfg!(target_arch = "wasm32") {
        // WebGL's are lower, but the ones it's sure to have are lower than what most have and the shaders need.
        adapter.limits()
    } else {
        wgpu::Limits::default().using_resolution(adapter.limits())
    };
    let wanted = wgpu::DeviceDescriptor { required_limits, ..Default::default() };
    let (device, queue) = adapter.request_device(&wanted).await.ok()?;
    let lost = Arc::new(AtomicBool::new(false));
    let losing = lost.clone();
    device.set_device_lost_callback(move |_, _| losing.store(true, Ordering::Relaxed));
    Some((Graphics { instance, adapter, device, queue, lost }, surface))
}

#[cfg(not(target_arch = "wasm32"))]
fn another(graphics: &Graphics, window: &Shared) -> Option<wgpu::Surface<'static>> {
    let surface = graphics.instance.create_surface(window.clone()).ok()?;
    graphics.adapter.is_surface_supported(&surface).then_some(surface)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gpu_screen(shared: &mut Option<Graphics>, window: &Shared, transparent: bool) -> Option<Screen> {
    let surface = match shared.as_ref().and_then(|graphics| another(graphics, window)) {
        Some(surface) => surface,
        None => {
            let (graphics, surface) = pollster::block_on(first(window))?;
            *shared = Some(graphics);
            surface
        }
    };
    ready(shared.as_ref()?, surface, window, transparent)
}

fn ready(graphics: &Graphics, surface: wgpu::Surface<'static>, window: &Shared, transparent: bool) -> Option<Screen> {
    let Graphics { adapter, device, queue, .. } = graphics;
    let physical = pixels_of(&**window);
    let mut config = surface.get_default_config(adapter, physical.width.max(1), physical.height.max(1))?;
    config.present_mode = wgpu::PresentMode::AutoVsync;
    // sRGB, so blending happens in linear light.
    let capabilities = surface.get_capabilities(adapter);
    config.format = capabilities.formats.iter().copied().find(wgpu::TextureFormat::is_srgb).unwrap_or(config.format);
    if transparent {
        // Metal calls it post-multiplied, but its layers take the premultiplied colours the renderer draws. Android offers
        // only `Inherit`, which is as the view it's in has it.
        let see_through = [
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::PostMultiplied,
            wgpu::CompositeAlphaMode::Inherit,
        ];
        let offered = see_through.into_iter().find(|mode| capabilities.alpha_modes.contains(mode));
        config.alpha_mode = offered.unwrap_or(config.alpha_mode);
        #[cfg(target_os = "android")]
        if offered.is_none() {
            tell_opaque();
        }
    }
    // WebGPU has no sRGB surfaces, but draws into one as though it were.
    let drawn_as = config.format.add_srgb_suffix();
    if drawn_as != config.format && cfg!(target_arch = "wasm32") {
        config.view_formats = vec![drawn_as];
    }
    surface.configure(device, &config);
    let renderer = Box::new(Renderer::new(device.clone(), queue.clone(), view_format(&config)));
    Some(Screen::Gpu { surface, config, renderer })
}

/// iOS counts only what's inside the safe area as the window's inside, and draws on all of it.
#[cfg(not(target_arch = "wasm32"))]
pub fn pixels_of(window: &dyn Window) -> PhysicalSize<u32> {
    if cfg!(target_os = "ios") { window.outer_size() } else { window.surface_size() }
}

#[cfg(target_arch = "wasm32")]
pub fn pixels_of(window: &dyn Window) -> PhysicalSize<u32> {
    let told = window.surface_size();
    match window.canvas().and_then(|canvas| room_of(&canvas)) {
        Some(room) => page_pixels(told, room, window.scale_factor()),
        None => told,
    }
}

/// What a page gives a canvas to draw on, which leaves out its padding.
#[cfg(target_arch = "wasm32")]
fn room_of(canvas: &web_sys::HtmlCanvasElement) -> Option<[f64; 2]> {
    let style = web_sys::window()?.get_computed_style(canvas).ok()??;
    let padding = |side: &str| {
        let given = style.get_property_value(&format!("padding-{side}")).unwrap_or_default();
        given.trim_end_matches("px").parse::<f64>().unwrap_or(0.0)
    };
    Some([
        f64::from(canvas.client_width()) - padding("left") - padding("right"),
        f64::from(canvas.client_height()) - padding("top") - padding("bottom"),
    ])
}

/// A browser that pretends to have another screen, as in a test, still counts the pixels of the real one. What it told is
/// right to the pixel otherwise, so a rounding's worth of difference is let be.
#[cfg(any(test, target_arch = "wasm32"))]
fn page_pixels(told: PhysicalSize<u32>, room: [f64; 2], scale: f64) -> PhysicalSize<u32> {
    let [width, height] = room.map(|side| side.max(0.0) * scale);
    let near = |told: u32, counted: f64| (f64::from(told) - counted).abs() <= scale.max(2.0);
    if near(told.width, width) && near(told.height, height) {
        return told;
    }
    PhysicalSize::new(width.round() as u32, height.round() as u32)
}

pub fn present_mode(frames: Frames) -> wgpu::PresentMode {
    match frames {
        Frames::Free => wgpu::PresentMode::AutoNoVsync,
        Frames::WithScreen | Frames::AtMost(_) => wgpu::PresentMode::AutoVsync,
    }
}

pub fn view_format(config: &wgpu::SurfaceConfiguration) -> wgpu::TextureFormat {
    config.view_formats.first().copied().unwrap_or(config.format)
}

#[cfg(target_arch = "wasm32")]
impl Screen {
    pub fn settle(&mut self, window: &Shared, transparent: bool) -> bool {
        let Screen::Waiting(making) = self else { return true };
        let Some(made) = making.borrow_mut().take() else { return false };
        let gpu = made.and_then(|(graphics, surface)| ready(&graphics, surface, window, transparent));
        let Some(screen) = gpu.or_else(|| cpu_screen(window).ok()) else { return false };
        *self = screen;
        true
    }
}

#[cfg(target_os = "android")]
fn tell_opaque() {
    if has_views() {
        tell(Tell::Opaque, 0, "", &Data::default());
    }
}

pub fn cpu_screen(window: &Shared) -> Result<Screen, String> {
    #[cfg(target_os = "android")]
    tell_opaque();
    let undrawable = |why: SoftBufferError| format!("the window can't be drawn into: {why}");
    let context = softbuffer::Context::new(window.clone()).map_err(undrawable)?;
    let surface = softbuffer::Surface::new(&context, window.clone()).map_err(undrawable)?;
    Ok(Screen::Cpu { surface, picture: Pixmap::new(0, 0), textures: Textures::new() })
}

/// softbuffer takes 0x00RRGGBB.
pub fn present(surface: &mut softbuffer::Surface<Shared, Shared>, picture: &Pixmap) {
    let (Some(width), Some(height)) = (NonZeroU32::new(picture.width), NonZeroU32::new(picture.height)) else {
        return;
    };
    if surface.resize(width, height).is_err() {
        return;
    }
    let Ok(mut buffer) = surface.buffer_mut() else { return };
    for (word, [red, green, blue, _]) in buffer.iter_mut().zip(picture.data.as_chunks::<4>().0) {
        *word = u32::from(*red) << 16 | u32::from(*green) << 8 | u32::from(*blue);
    }
    buffer.present().ok();
}

#[cfg(test)]
mod tests {
    use winit::dpi::PhysicalSize;

    use super::page_pixels;

    #[test]
    fn a_page_goes_by_the_screen_it_is_told_of() {
        let told = PhysicalSize::new(1126, 1689);
        assert_eq!(page_pixels(told, [751.0, 1126.0], 1.5), told, "its rounding is kept");
        assert_eq!(page_pixels(PhysicalSize::new(390, 780), [390.0, 780.0], 2.0), PhysicalSize::new(780, 1560));
        assert_eq!(page_pixels(PhysicalSize::new(780, 1560), [390.0, 780.0], 1.0), PhysicalSize::new(390, 780));
    }
}
