#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod arrange;
mod colors;
mod highlight;
mod listing;
#[cfg_attr(target_arch = "wasm32", path = "platform/web.rs")]
mod platform;
mod privacy;
mod reveal;
mod scan;
mod shade;
mod tree;
mod treemap;
mod view;
mod words;
mod work;

use std::path::{Path, PathBuf};

use guipui::element::Element;
use guipui::file::File;
use guipui::ui::Ui;
use guipui_window::app::run_app;
use guipui_window::{RunError, Window};

use crate::app::{App, Msg};
#[cfg(target_arch = "wasm32")]
use crate::listing::pretend::DISK;
use crate::privacy::Privacy;
use crate::view::{refresh, view};

impl guipui_window::app::App for App {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view(self)
    }

    fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
        self.update(message);
    }

    fn show(&mut self, ui: &mut Ui<Msg>) {
        refresh(self, ui);
    }

    fn idle(&mut self, ui: &mut Ui<Msg>) -> bool {
        ui.rect_of("map").is_some_and(|rect| self.place_map(rect))
    }

    fn dropped(&mut self, file: File, _ui: &mut Ui<Msg>) {
        if let Some(folder) = file.path().map(Path::to_owned) {
            self.update(Msg::Open(folder));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn first_folder() -> Option<PathBuf> {
    std::env::args_os().nth(1).map(PathBuf::from)
}

#[cfg(target_arch = "wasm32")]
fn first_folder() -> Option<PathBuf> {
    Some(PathBuf::from(DISK))
}

fn main() -> Result<(), RunError> {
    let window = Window { title: "Disk space".to_owned(), width: 1440, height: 900, ..Window::default() };
    run_app(window, |handle, window| {
        let mut app = App::new(handle, Privacy::of_this_system());
        if let Some(folder) = first_folder() {
            app.open(folder);
        }
        window.background = app.look.theme.background;
        app
    })
}

#[cfg(test)]
mod tests;
