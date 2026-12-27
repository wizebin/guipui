#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Linux and a browser have no tray icon or shortcuts here, so what serves them goes unused.
#![cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
mod app;
mod capture;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
mod display;
mod files;
mod folder;
mod gif_file;
mod picture;
mod recorder;
mod selection;
mod settings;
mod shortcuts;
mod view;
#[cfg(any(target_arch = "wasm32", test))]
mod web;

use guipui_window::RunError;

#[cfg(not(target_arch = "wasm32"))]
use crate::desktop::run;
#[cfg(target_arch = "wasm32")]
use crate::web::run;

fn main() -> Result<(), RunError> {
    run()
}

#[cfg(test)]
mod tests;
