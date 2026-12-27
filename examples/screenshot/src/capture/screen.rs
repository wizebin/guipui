use guipui::geometry::Rect;
use guipui::paint::image::Pixmap;
use xcap::image::RgbaImage;
use xcap::{Monitor, Window, XCapError, XCapResult};

use crate::capture::{Capture, Fault, WindowInfo};
use crate::desktop::system::may_record;
use crate::display::{Display, PixelRect};
use crate::picture::crop;

/// Parts of the system that own windows nobody means when they say one, some covering the whole screen unseen.
const SYSTEM: [&str; 8] = [
    "Window Server",
    "Dock",
    "Control Center",
    "Control Centre",
    "SystemUIServer",
    "Notification Center",
    "Notification Centre",
    "Spotlight",
];
const LEAST: f32 = 40.0;

pub struct Screen;

fn failed(error: XCapError) -> Fault {
    Fault::Failed(error.to_string())
}

fn pixmap(image: RgbaImage) -> Pixmap {
    let (width, height) = image.dimensions();
    Pixmap::picture(width, height, image.into_raw())
}

fn monitor(id: u32) -> Result<Monitor, Fault> {
    let found = Monitor::all().map_err(failed)?.into_iter().find(|monitor| monitor.id().is_ok_and(|own| own == id));
    found.ok_or(Fault::Gone("display"))
}

fn bounds_of(monitor: &Monitor) -> XCapResult<Rect> {
    Ok(Rect::new(monitor.x()? as f32, monitor.y()? as f32, monitor.width()? as f32, monitor.height()? as f32))
}

fn described(monitor: &Monitor) -> XCapResult<Display> {
    let bounds = bounds_of(monitor)?;
    let scale = monitor.scale_factor()?;
    // Windows already counts in physical pixels.
    let density = if cfg!(target_os = "macos") { scale } else { 1.0 };
    let pixels = ((bounds.width * density).round() as u32, (bounds.height * density).round() as u32);
    let name = monitor.friendly_name().unwrap_or_else(|_| "Display".to_owned());
    Ok(Display { id: monitor.id()?, name, bounds, pixels, scale, primary: monitor.is_primary()? })
}

fn listed(window: &Window) -> XCapResult<WindowInfo> {
    let bounds = Rect::new(window.x()? as f32, window.y()? as f32, window.width()? as f32, window.height()? as f32);
    Ok(WindowInfo { id: window.id()?, app: window.app_name()?, title: window.title().unwrap_or_default(), bounds })
}

fn worth_showing(window: &Window) -> bool {
    window.pid().is_ok_and(|pid| pid != std::process::id()) && !window.is_minimized().unwrap_or(false)
}

impl Capture for Screen {
    fn allowed(&self) -> bool {
        may_record()
    }

    fn displays(&self) -> Vec<Display> {
        Monitor::all().unwrap_or_default().iter().filter_map(|monitor| described(monitor).ok()).collect()
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, Fault> {
        if !self.allowed() {
            return Err(Fault::NoPermission);
        }
        let mut windows = Window::all().map_err(failed)?;
        windows.sort_by_key(|window| std::cmp::Reverse(window.z().unwrap_or(i32::MIN)));
        let shown = windows.iter().filter(|window| worth_showing(window)).filter_map(|window| listed(window).ok());
        let real = |window: &WindowInfo| {
            window.bounds.width >= LEAST && window.bounds.height >= LEAST && !SYSTEM.contains(&window.app.as_str())
        };
        Ok(shown.filter(real).collect())
    }

    fn display(&self, id: u32) -> Result<Pixmap, Fault> {
        monitor(id)?.capture_image().map(pixmap).map_err(failed)
    }

    fn window(&self, id: u32) -> Result<Pixmap, Fault> {
        let windows = Window::all().map_err(failed)?;
        let found = windows.into_iter().find(|window| window.id().is_ok_and(|own| own == id));
        found.ok_or(Fault::Gone("window"))?.capture_image().map(pixmap).map_err(failed)
    }

    /// `xcap` takes whole points on macOS, so this asks for those around the area and trims.
    fn area(&self, display: u32, area: &PixelRect) -> Result<Pixmap, Fault> {
        let monitor = monitor(display)?;
        let bounds = bounds_of(&monitor).map_err(failed)?;
        let density = if cfg!(target_os = "macos") { monitor.scale_factor().map_err(failed)? } else { 1.0 };
        let (left, top) = ((area.x as f32 / density).floor() as u32, (area.y as f32 / density).floor() as u32);
        let reach = |end: u32, most: f32| (end as f32 / density).ceil().min(most) as u32;
        let (right, bottom) = (reach(area.x + area.width, bounds.width), reach(area.y + area.height, bounds.height));
        let taken = monitor
            .capture_region(left, top, right.saturating_sub(left), bottom.saturating_sub(top))
            .map(pixmap)
            .map_err(failed)?;
        let within = PixelRect {
            x: area.x - (left as f32 * density).round() as u32,
            y: area.y - (top as f32 * density).round() as u32,
            ..*area
        };
        crop(&taken, &within).ok_or(Fault::Gone("area"))
    }
}
