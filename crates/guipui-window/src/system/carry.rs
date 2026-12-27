//! Files being dragged over a window. winit says that there are some, but not where.

#[cfg(any(target_os = "linux", target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(any(target_os = "linux", target_arch = "wasm32"))]
use guipui::file::File;
use guipui::geometry::Point;
use winit::window::Window;

#[cfg(any(target_os = "linux", target_arch = "wasm32"))]
pub static TAKES: AtomicBool = AtomicBool::new(true);

#[cfg(any(target_os = "linux", target_arch = "wasm32"))]
pub fn takes() -> bool {
    TAKES.load(Ordering::Relaxed)
}

#[cfg(any(target_os = "linux", target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub enum Carried {
    Over { surface: usize, position: Point },
    Left,
    Dropped(Vec<File>),
}

#[cfg(target_os = "macos")]
pub fn pointer_in(window: &Window) -> Option<Point> {
    crate::system::macos::pointer_in(window)
}

#[cfg(windows)]
pub fn pointer_in(window: &Window) -> Option<Point> {
    let mut at = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // SAFETY: it only writes to `at`.
    let found = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at) } != 0;
    let corner = window.inner_position().ok().filter(|_| found)?;
    Some(Point::new((at.x - corner.x) as f32, (at.y - corner.y) as f32))
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn pointer_in(_window: &Window) -> Option<Point> {
    None
}
