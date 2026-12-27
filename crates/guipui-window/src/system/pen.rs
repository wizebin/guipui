//! How hard a pen presses, which winit doesn't say.

/// None when what moved or pressed last was a mouse.
#[cfg(target_os = "macos")]
pub fn pen_pressure() -> Option<f32> {
    crate::system::macos::pen_pressure()
}

#[cfg(target_arch = "wasm32")]
pub fn pen_pressure() -> Option<f32> {
    crate::web::pen_pressure()
}

/// Windows gives a pen as a touch, and its pressure comes with that.
#[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
pub fn pen_pressure() -> Option<f32> {
    None
}
