//! A list of people that can be searched and added to, kept in a file. The guide goes through it.

mod app;
mod people;
#[cfg_attr(target_arch = "wasm32", path = "store/web.rs")]
mod store;
mod view;

use std::path::PathBuf;

use guipui::element::Element;
use guipui::ui::Ui;
use guipui_window::app::run_app;
use guipui_window::{RunError, Window};

use crate::app::{App, Msg};
use crate::view::{THEME, view};

impl guipui_window::app::App for App {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view(self)
    }

    fn update(&mut self, message: Msg, ui: &mut Ui<Msg>) {
        self.take(message, ui);
    }

    fn closing(&mut self, _ui: &mut Ui<Msg>) {
        self.saver.finish();
    }
}

fn main() -> Result<(), RunError> {
    let path = std::env::args_os().nth(1).map_or_else(|| PathBuf::from("contacts.txt"), PathBuf::from);
    let window = Window {
        title: "Contacts".to_owned(),
        width: 480,
        height: 640,
        background: THEME.background,
        ..Window::default()
    };
    run_app(window, |handle, _| App::new(path, handle))
}

#[cfg(test)]
mod tests;
