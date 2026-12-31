//! Windows beside the main one.

#[cfg(windows)]
use std::mem;

use guipui::element::Element;
#[cfg(not(target_arch = "wasm32"))]
use guipui::geometry::Insets;
use guipui::geometry::{Rect, Size};
use guipui::paint::image::ImageId;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;

use crate::pane::Pane;
#[cfg(target_os = "macos")]
use crate::system::macos::screens;
use crate::viewport::Shown;
use crate::{Request, Viewport, Window};

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub id: u32,
    pub name: Option<String>,
    pub bounds: Rect,
    /// What the menu bar, the Dock or a taskbar leave of it. Linux doesn't say, and it's all of it there.
    pub free: Rect,
    pub scale: f32,
    pub primary: bool,
}

/// The system's own, which all fit.
fn id_of(monitor: &MonitorHandle) -> u32 {
    monitor.native_id() as u32
}

#[cfg(target_os = "macos")]
fn kept(monitor: &MonitorHandle, _scale: f32) -> Insets {
    screens::kept(monitor)
}

#[cfg(windows)]
fn kept(monitor: &MonitorHandle, scale: f32) -> Insets {
    let mut about = MONITORINFO { cbSize: mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: winit's own handle, and `about` says how large it is.
    if unsafe { GetMonitorInfoW(monitor.native_id() as *mut _, &mut about) } == 0 {
        return Insets::ZERO;
    }
    let (all, free) = (about.rcMonitor, about.rcWork);
    Insets {
        left: (free.left - all.left) as f32 / scale,
        top: (free.top - all.top) as f32 / scale,
        right: (all.right - free.right) as f32 / scale,
        bottom: (all.bottom - free.bottom) as f32 / scale,
    }
}

#[cfg(not(any(target_os = "macos", windows, target_arch = "wasm32")))]
fn kept(_monitor: &MonitorHandle, _scale: f32) -> Insets {
    Insets::ZERO
}

pub(crate) fn find(event_loop: &dyn ActiveEventLoop, id: u32) -> Option<MonitorHandle> {
    event_loop.available_monitors().find(|monitor| id_of(monitor) == id)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn displays(event_loop: &dyn ActiveEventLoop) -> Vec<Display> {
    let primary = event_loop.primary_monitor();
    let described = |monitor: MonitorHandle| {
        let scale = monitor.scale_factor() as f32;
        let corner = monitor.position().unwrap_or_default();
        let size = monitor.current_video_mode().map(|mode| mode.size()).unwrap_or_default();
        let [x, y] = [corner.x, corner.y].map(|edge| edge as f32 / scale);
        let [width, height] = [size.width, size.height].map(|edge| edge as f32 / scale);
        let (bounds, kept) = (Rect::new(x, y, width, height), kept(&monitor, scale));
        let free =
            Rect::new(x + kept.left, y + kept.top, width - kept.left - kept.right, height - kept.top - kept.bottom);
        Display {
            id: id_of(&monitor),
            name: monitor.name().map(Into::into),
            bounds,
            free,
            scale,
            primary: primary.as_ref() == Some(&monitor),
        }
    };
    event_loop.available_monitors().map(described).collect()
}

#[cfg(feature = "testing")]
#[derive(Clone, Copy)]
enum Measured {
    ByFonts,
    Evenly,
}

/// The windows besides the main one, each with an interface of its own. Their messages go where the main one's do.
pub struct Windows<M: Clone + 'static> {
    pub(crate) panes: Vec<Pane<M>>,
    pub(crate) closed: Vec<Pane<M>>,
    pub(crate) displays: Vec<Display>,
    fonts: Fonts,
    /// With no screen, and none of the system's clipboard.
    #[cfg(feature = "testing")]
    apart: Option<Measured>,
}

impl<M: Clone + 'static> Windows<M> {
    pub(crate) fn new(fonts: Fonts) -> Windows<M> {
        Windows {
            panes: Vec::new(),
            closed: Vec::new(),
            displays: Vec::new(),
            fonts,
            #[cfg(feature = "testing")]
            apart: None,
        }
    }

    #[cfg(feature = "testing")]
    pub(crate) fn apart(fonts: Option<Fonts>) -> Windows<M> {
        let measured = if fonts.is_some() { Measured::ByFonts } else { Measured::Evenly };
        Windows { apart: Some(measured), ..Windows::new(fonts.unwrap_or_default()) }
    }

    fn make(&self, name: &str, window: Window, root: Element<M>) -> Pane<M> {
        #[cfg(feature = "testing")]
        if let Some(measured) = self.apart {
            let ui = window.shows(Ui::new(size_of(&window), root));
            return Pane::showing(
                name,
                window,
                match measured {
                    Measured::ByFonts => ui.with_measure(self.fonts.clone()),
                    Measured::Evenly => ui,
                },
            );
        }
        Pane::new(name, window, root, &self.fonts)
    }

    fn pane(&mut self, name: &str) -> Option<&mut Pane<M>> {
        self.panes.iter_mut().find(|pane| pane.name == name)
    }

    /// Opens one by this name, or gives the open one a new root.
    pub fn open(&mut self, name: &str, window: Window, root: Element<M>) -> &mut Ui<M> {
        let place = self.panes.iter().position(|pane| pane.name == name);
        let place = place.unwrap_or(self.panes.len());
        if let Some(pane) = self.panes.get_mut(place) {
            pane.ui.set_root(root);
        } else {
            self.panes.push(self.make(name, window, root));
        }
        &mut self.panes[place].ui
    }

    /// Sent when the user closes it, which then does nothing else. Close it in answer.
    pub fn on_close(&mut self, name: &str, message: M) {
        if let Some(pane) = self.pane(name) {
            pane.on_close = Some(message);
        }
    }

    pub fn close(&mut self, name: &str) {
        if let Some(place) = self.panes.iter().position(|pane| pane.name == name) {
            self.closed.push(self.panes.remove(place));
        }
    }

    pub fn is_open(&self, name: &str) -> bool {
        self.panes.iter().any(|pane| pane.name == name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.panes.iter().map(|pane| pane.name.as_str())
    }

    pub fn ui(&mut self, name: &str) -> Option<&mut Ui<M>> {
        self.pane(name).map(|pane| &mut pane.ui)
    }

    /// `Menus`, `Tray` and `PressTray` are for the main window only.
    pub fn request(&mut self, name: &str, request: Request) {
        if request == Request::Close {
            self.close(name);
        } else if let Some(pane) = self.pane(name) {
            pane.asked.push(request);
        }
    }

    pub fn show_viewport(&mut self, name: &str, id: ImageId, viewport: Box<dyn Viewport>) {
        if let Some(pane) = self.pane(name) {
            pane.viewports.push(Shown::new(id, viewport));
        }
    }

    pub fn displays(&self) -> &[Display] {
        &self.displays
    }
}

pub(crate) fn size_of(window: &Window) -> Size {
    Size::new(window.width as f32, window.height as f32)
}

#[cfg(test)]
mod tests {
    use guipui::access::Role;
    use guipui::element::{Element, column};
    use guipui::text::fonts::Fonts;

    use super::Windows;
    use crate::{Request, Window};

    fn named(words: &str) -> Element<u8> {
        column().role(Role::Group).label(words)
    }

    fn says(windows: &mut Windows<u8>, name: &str) -> Vec<String> {
        let ui = windows.ui(name).expect("it's open");
        ui.access_tree().into_iter().map(|node| node.name.to_string()).filter(|name| !name.is_empty()).collect()
    }

    #[test]
    fn opening_one_again_changes_what_it_shows_and_closing_takes_it_away() {
        let mut windows = Windows::new(Fonts::new());
        windows.open("first", Window::default(), named("one"));
        windows.open("second", Window::default(), named("two"));
        windows.open("first", Window::default(), named("changed"));
        assert_eq!(windows.names().collect::<Vec<_>>(), ["first", "second"]);
        assert_eq!(says(&mut windows, "first"), ["changed"]);
        windows.request("first", Request::Close);
        windows.close("nothing by this name");
        assert!(!windows.is_open("first") && windows.is_open("second"));
        assert_eq!(windows.closed.len(), 1, "for the event loop to put away");
        assert!(windows.ui("first").is_none());
    }
}
