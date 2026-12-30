//! Tells the system's screen reader what's in a window, and hears what it asks.

use accesskit::ActionRequest;
#[cfg(not(target_arch = "wasm32"))]
pub use asks::Asks;
#[cfg(not(target_arch = "wasm32"))]
pub use system::Adapter;
use winit::window::WindowId;

#[cfg(not(target_arch = "wasm32"))]
mod asks;

#[cfg(target_os = "android")]
#[path = "reader/android.rs"]
mod system;
#[cfg(any(target_os = "macos", target_os = "ios", windows))]
#[path = "reader/view.rs"]
mod system;
#[cfg(target_os = "linux")]
#[path = "reader/linux.rs"]
mod system;

#[derive(Debug)]
pub struct Event {
    pub window: WindowId,
    pub asked: Asked,
}

#[derive(Debug)]
pub enum Asked {
    Tree,
    Action(ActionRequest),
    Stopped,
}
