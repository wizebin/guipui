use accesskit::TreeUpdate;
#[cfg(target_os = "ios")]
use accesskit_ios::SubclassingAdapter;
#[cfg(target_os = "macos")]
use accesskit_macos::SubclassingAdapter;
#[cfg(windows)]
use accesskit_windows::{HWND, SubclassingAdapter};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use super::asks::Asks;

pub struct Adapter(SubclassingAdapter);

impl Adapter {
    /// None if the window isn't of the kind this system has. The window can't have been shown yet.
    pub fn new(_event_loop: &dyn ActiveEventLoop, window: &dyn Window, asks: &Asks) -> Option<Adapter> {
        match window.window_handle().ok()?.as_raw() {
            // SAFETY: winit hands out a live view, on the main thread, and it outlives the adapter.
            #[cfg(target_os = "macos")]
            RawWindowHandle::AppKit(handle) => {
                Some(Adapter(unsafe { SubclassingAdapter::new(handle.ns_view.as_ptr(), asks.clone(), asks.clone()) }))
            }
            // SAFETY: as above.
            #[cfg(target_os = "ios")]
            RawWindowHandle::UiKit(handle) => Some(Adapter(unsafe {
                SubclassingAdapter::new(handle.ui_view.as_ptr(), asks.clone(), asks.clone(), asks.clone())
            })),
            #[cfg(windows)]
            RawWindowHandle::Win32(handle) => {
                let window = HWND(handle.hwnd.get() as *mut _);
                Some(Adapter(SubclassingAdapter::new(window, asks.clone(), asks.clone())))
            }
            _ => None,
        }
    }

    pub fn update_if_active(&mut self, tree: impl FnOnce() -> TreeUpdate) {
        if let Some(events) = self.0.update_if_active(tree) {
            events.raise();
        }
    }

    #[cfg_attr(not(target_os = "macos"), expect(clippy::unused_self))]
    pub fn follow(&mut self, _window: &dyn Window, event: &WindowEvent) {
        #[cfg(target_os = "macos")]
        if let WindowEvent::Focused(focused) = event
            && let Some(events) = self.0.update_view_focus_state(*focused)
        {
            events.raise();
        }
        #[cfg(not(target_os = "macos"))]
        let _ = event;
    }
}
