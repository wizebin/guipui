pub mod desktop_blur;
pub mod floating;
pub mod quitting;
pub mod screens;

use std::collections::HashSet;
use std::ops::Deref;
use std::time::Duration;

use guipui::paint::Color;
use guipui::platform::Preferences;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSApplicationPresentationOptions, NSEvent, NSEventSubtype, NSEventType, NSView, NSWorkspace,
};
use objc2_core_graphics::CGColor;
use objc2_quartz_core::kCAGravityBottomLeft;
use winit::platform::macos::WindowExtMacOS;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

pub fn view(window: &dyn Window) -> Option<Retained<NSView>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    // SAFETY: winit hands out a live `NSView`, on the main thread.
    unsafe { Retained::retain(handle.ns_view.as_ptr().cast()) }
}

pub fn layer_color(color: Color) -> impl Deref<Target = CGColor> + use<> {
    let Color { red, green, blue, alpha } = color;
    CGColor::new_srgb(red.into(), green.into(), blue.into(), alpha.into())
}

pub fn keep_frames_unstretched(window: &dyn Window, background: Color) {
    let Some(view) = view(window) else { return };
    // SAFETY: wgpu has added its layer by now, and nothing changes the layers while they're gone through.
    let Some(layers) = view.layer().and_then(|root| unsafe { root.sublayers() }) else { return };
    let color = layer_color(background);
    for layer in layers {
        // The bottom is the top here, as winit's view is flipped. SAFETY: a constant of the system's.
        layer.setContentsGravity(unsafe { kCAGravityBottomLeft });
        layer.setBackgroundColor(Some(&color));
    }
}

pub fn preferences(dark: Option<bool>) -> Preferences {
    let workspace = NSWorkspace::sharedWorkspace();
    Preferences {
        dark,
        less_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        more_contrast: workspace.accessibilityDisplayShouldIncreaseContrast(),
        double_click: Duration::try_from_secs_f64(NSEvent::doubleClickInterval()).ok(),
    }
}

/// Asks the event winit is passing on.
pub fn pen_pressure() -> Option<f32> {
    let event = NSApplication::sharedApplication(MainThreadMarker::new()?).currentEvent()?;
    let from_pointer = matches!(
        event.r#type(),
        NSEventType::LeftMouseDown | NSEventType::LeftMouseUp | NSEventType::LeftMouseDragged | NSEventType::MouseMoved
    );
    // Any other kind of event has neither, and asking is an error.
    (from_pointer && event.subtype() == NSEventSubtype::TabletPoint).then(|| event.pressure())
}

/// The windows covering a screen. winit puts the Dock and menu bar back as they were when each window covered its own,
/// which with several could be hidden.
#[derive(Default)]
pub struct Covers {
    windows: HashSet<WindowId>,
    before: Option<NSApplicationPresentationOptions>,
}

impl Covers {
    pub fn cover(&mut self, window: &dyn Window, cover: bool) {
        let Some(app) = MainThreadMarker::new().map(NSApplication::sharedApplication) else { return };
        if cover && self.windows.is_empty() {
            self.before = Some(app.presentationOptions());
        }
        let changed = if cover { self.windows.insert(window.id()) } else { self.windows.remove(&window.id()) };
        if !changed {
            return;
        }
        let covered = app.presentationOptions();
        window.set_simple_fullscreen(cover);
        if !cover {
            let left = if self.windows.is_empty() { self.before.take() } else { Some(covered) };
            left.inspect(|options| app.setPresentationOptions(*options));
        }
    }
}
