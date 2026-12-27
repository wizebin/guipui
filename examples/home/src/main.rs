//! The website's front page.

mod counter;
mod kit;
mod logo;
mod page;

use guipui::element::Element;
use guipui::platform::Preferences;
use guipui::ui::Ui;
use guipui_widgets::theme::Theme;
use guipui_window::app::{App, Handle, run_app};
#[cfg(target_arch = "wasm32")]
use guipui_window::web::INTER;
use guipui_window::{Request, RunError, Window};

use crate::kit::backdrop::Flow;
use crate::page::{PageProps, page};

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Visit(String),
    Preferences(Preferences),
}

struct Home {
    handle: Handle<Msg>,
    theme: Theme,
    flow: Flow,
}

impl App for Home {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        page(PageProps { flow: self.flow.clone() }).provide(self.theme)
    }

    fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
        match message {
            Msg::Visit(address) => self.handle.request(Request::Visit(address)),
            Msg::Preferences(preferences) => self.theme = Theme::of(&preferences),
        }
    }

    fn preferences(&mut self, preferences: &Preferences) -> Option<Msg> {
        Some(Msg::Preferences(*preferences))
    }
}

#[cfg(target_arch = "wasm32")]
fn fonts() -> Vec<Vec<u8>> {
    [INTER, include_bytes!("../../kitchen-sink/fonts/JetBrainsMono.ttf")].map(<[u8]>::to_vec).to_vec()
}

#[cfg(not(target_arch = "wasm32"))]
fn fonts() -> Vec<Vec<u8>> {
    Vec::new()
}

fn main() -> Result<(), RunError> {
    let window = Window { title: "guipui".to_owned(), width: 1200, height: 860, fonts: fonts(), ..Window::default() };
    run_app(window, |handle, window| {
        let theme = Theme::DARK;
        window.background = theme.background;
        Home { handle, theme, flow: Flow::default() }
    })
}

#[cfg(test)]
mod tests;
