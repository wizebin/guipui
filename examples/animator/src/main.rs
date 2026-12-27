#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod brush;
mod camera;
mod color;
mod desktop;
mod document;
mod export;
mod fill;
mod format;
mod history;
mod keys;
#[cfg_attr(target_arch = "wasm32", path = "platform/browser.rs")]
#[cfg_attr(not(target_arch = "wasm32"), path = "platform/native.rs")]
mod platform;
mod playback;
mod raster;
mod resample;
#[cfg(any(test, target_arch = "wasm32"))]
mod sample;
mod session;
mod stage;
#[cfg(not(target_arch = "wasm32"))]
mod unfinished;
mod view;

use guipui_window::RunError;

use crate::desktop::open_window;

fn main() -> Result<(), RunError> {
    open_window()
}

#[cfg(test)]
mod tests;
