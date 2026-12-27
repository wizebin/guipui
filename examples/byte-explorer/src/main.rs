#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
use std::env;

#[cfg(not(target_arch = "wasm32"))]
use guipui::file::File;
#[cfg(not(target_arch = "wasm32"))]
use guipui_host::clipboard::SystemClipboard;
use guipui_window::app::{Handle, run_app};
#[cfg(target_arch = "wasm32")]
use guipui_window::web::INTER;
use guipui_window::{RunError, Window};

use crate::app::{App, Leaving, Msg};

mod app;
mod disk;
mod document;
mod find;
mod format;
mod highlight;
mod overview;
mod place;
mod rows;
mod sample;
#[cfg(not(target_arch = "wasm32"))]
mod save;
#[cfg(test)]
mod scratch;
mod source;
#[cfg(not(target_arch = "wasm32"))]
mod store;
mod view;

#[cfg(not(target_arch = "wasm32"))]
const INTER: &[u8] = include_bytes!("../../../crates/guipui-window/fonts/Inter.ttf");
const MONO: &[u8] = include_bytes!("../fonts/JetBrainsMonoNL-Regular.ttf");

/// The first is used for everything that doesn't ask for another.
fn fonts() -> Vec<Vec<u8>> {
    vec![INTER.to_vec(), MONO.to_vec()]
}

#[cfg(target_arch = "wasm32")]
fn start(handle: Handle<Msg>, _window: &mut Window) -> App {
    handle.send(Msg::Leave(Leaving::Sample));
    App::new(handle, None, None)
}

#[cfg(not(target_arch = "wasm32"))]
fn start(handle: Handle<Msg>, _window: &mut Window) -> App {
    if let Some(path) = env::args_os().nth(1) {
        handle.send(Msg::Leave(Leaving::Open(File::at(path))));
    }
    App::new(handle, store::config_folder(), Some(Box::new(SystemClipboard)))
}

fn main() -> Result<(), RunError> {
    let window = Window {
        title: "Byte explorer".to_owned(),
        width: 1280,
        height: 800,
        fonts: fonts(),
        menus: view::menus(),
        controllers: false,
        ..Window::default()
    };
    run_app(window, start)
}
