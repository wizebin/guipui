use std::collections::HashSet;
use std::time::Duration;

use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::platform::Preferences;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationPresentationOptions, NSEvent, NSEventSubtype, NSEventType, NSView, NSWorkspace,
};
use objc2_core_graphics::CGColor;
use objc2_quartz_core::kCAGravityBottomLeft;
use winit::platform::macos::WindowExtMacOS;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

pub fn keep_frames_unstretched(window: &Window, background: Color) {
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    // SAFETY: winit hands out a live `NSView`, on the main thread, and the window outlives this call.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    // SAFETY: wgpu has added its layer by now, and nothing changes the layers while they're gone through.
    let Some(layers) = view.layer().and_then(|root| unsafe { root.sublayers() }) else { return };
    let [red, green, blue] = [background.red, background.green, background.blue].map(f64::from);
    let color = CGColor::new_srgb(red, green, blue, f64::from(background.alpha));
    for layer in layers {
        // The bottom is the top here, as winit's view is flipped. SAFETY: a constant of the system's.
        layer.setContentsGravity(unsafe { kCAGravityBottomLeft });
        layer.setBackgroundColor(Some(&color));
    }
}

pub fn pointer_in(window: &Window) -> Option<Point> {
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    // SAFETY: as above.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let at = view.convertPoint_fromView(view.window()?.mouseLocationOutsideOfEventStream(), None);
    let scale = window.scale_factor();
    Some(Point::new((at.x * scale) as f32, (at.y * scale) as f32))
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
    pub fn cover(&mut self, window: &Window, cover: bool) {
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
