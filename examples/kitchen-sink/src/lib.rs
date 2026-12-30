mod app;
mod demos;
mod gallery;
mod kit;
mod tray;
mod view;

#[cfg(test)]
mod tests;

use std::io;

use guipui::element::Element;
use guipui::file::File;
use guipui::paint::display::Hints;
use guipui::paint::image::ImageId;
use guipui::platform::Preferences;
use guipui::ui::Ui;
use guipui_sound::{Clip, Manner, Sounds};
use guipui_widgets::theme::Theme;
use guipui_window::app::{Handle, run_app};
use guipui_window::dialog::Dialog;
use guipui_window::link::Link;
use guipui_window::pad::Pad;
#[cfg(any(target_os = "ios", target_os = "android"))]
use guipui_window::phone::INTER;
#[cfg(target_arch = "wasm32")]
use guipui_window::web::INTER;
use guipui_window::{Request, RunError, Showing, Viewport, Window};

use crate::app::{App, Msg, SEARCH, Tube};
use crate::kit::creature;
use crate::kit::notes::plucked;
use crate::kit::shaders::tube;
use crate::kit::world;
use crate::view::{show_in_sidebar, view};

fn hints(theme: &Theme) -> Hints {
    Hints { background: theme.text, color: theme.background, radius: theme.radius, ..Hints::default() }
}

/// A page can't use the system's fonts, and code is shown in a monospaced one.
#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
fn fonts() -> Vec<Vec<u8>> {
    // Inter has no Hebrew, and a page can't use what the system has.
    let hebrew = include_bytes!("../fonts/NotoSansHebrew.ttf");
    [INTER, include_bytes!("../fonts/JetBrainsMono.ttf"), hebrew].map(<[u8]>::to_vec).to_vec()
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
fn fonts() -> Vec<Vec<u8>> {
    Vec::new()
}

struct Kitchen {
    app: App,
    handle: Handle<Msg>,
    seen: Seen,
    sounds: Sounds,
    plucked: Clip,
}

/// What the window was last given, as setting it again would do it over.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    theme: Theme,
    open: Option<&'static str>,
    tube: Tube,
}

impl Seen {
    fn of(app: &App) -> Seen {
        Seen { theme: app.theme, open: app.open, tube: app.tube }
    }
}

impl Kitchen {
    fn choose_files(&self) {
        let Some(waker) = self.handle.waker() else { return };
        let handle = self.handle.clone();
        Dialog::new().title("Choose some files").open_many(waker, move |files| {
            if !files.is_empty() {
                handle.send(Msg::Give(files));
            }
        });
    }

    fn save_list(&self) {
        let Some(waker) = self.handle.waker() else { return };
        let handle = self.handle.clone();
        let saved = move |saved: io::Result<Option<File>>| match saved {
            Ok(Some(file)) => handle.send(Msg::Saved(format!("Saved {}", file.name()))),
            Ok(None) => {}
            Err(problem) => handle.send(Msg::Saved(format!("It couldn't be saved: {problem}"))),
        };
        let list = self.app.given.listed().into_bytes();
        Dialog::new().name("files.txt").kind("Text", &["txt"]).save(waker, list, saved);
    }
}

impl guipui_window::app::App for Kitchen {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view(&self.app)
    }

    fn update(&mut self, message: Msg, ui: &mut Ui<Msg>) {
        match message {
            Msg::Front => self.handle.request(Request::Focus),
            Msg::Note(speed) => drop(self.sounds.play_as(&self.plucked, Manner { speed, ..Manner::default() })),
            Msg::Buzz(buzz) => self.handle.request(Request::Buzz(buzz)),
            Msg::Quit => self.handle.request(Request::Close),
            Msg::ChooseFiles => self.choose_files(),
            Msg::SaveList => self.save_list(),
            Msg::Profile => ui.set_profiling(!ui.profiling()),
            Msg::FocusSearch => {
                self.app.update(message);
                self.show(ui);
                ui.focus_key(SEARCH);
            }
            _ => self.app.update(message),
        }
    }

    fn show(&mut self, ui: &mut Ui<Msg>) {
        ui.set_root(self.view());
        ui.set_keymap(self.app.keymap.clone());
        let before = std::mem::replace(&mut self.seen, Seen::of(&self.app));
        if self.seen.theme != before.theme {
            ui.set_hints(Some(hints(&self.app.theme)));
            self.handle.request(Request::Background(self.app.theme.background));
        }
        if self.seen.tube != before.tube {
            ui.set_overlay(self.app.tube.0.then(tube));
        }
        if self.seen.open != before.open {
            show_in_sidebar(ui, &self.app);
        }
    }

    fn link(&mut self, link: &Link, _ui: &mut Ui<Msg>) {
        self.app.update(link.segment(0).and_then(gallery::find).map_or(Msg::Home, |entry| Msg::Open(entry.id)));
        self.app.update(Msg::Search(link.get("find").unwrap_or_default().to_owned()));
    }

    fn address(&self) -> Option<Link> {
        let page = Link::new(self.app.open.unwrap_or_default());
        Some(if self.app.search.is_empty() { page } else { page.with("find", &self.app.search) })
    }

    fn pads(&mut self, pads: &[Pad], _ui: &mut Ui<Msg>) -> bool {
        self.app.update(Msg::Pads(pads.to_vec()));
        self.app.pads.kept
    }

    fn showing(&mut self, showing: Showing, _ui: &mut Ui<Msg>) {
        self.sounds.rest(!showing.seen);
    }

    fn preferences(&mut self, preferences: &Preferences) -> Option<Msg> {
        Some(Msg::Preferences(*preferences))
    }

    fn viewports(&mut self) -> Vec<(ImageId, Box<dyn Viewport>)> {
        vec![(creature::PICTURE, self.app.creature.viewport()), (world::PICTURE, self.app.world.viewport())]
    }
}

pub fn run() -> Result<(), RunError> {
    let window = Window {
        title: "guipui kitchen sink".to_owned(),
        width: 1120,
        height: 780,
        fonts: fonts(),
        fills_edges: true,
        tray: Some(tray::tray()),
        ..Window::default()
    };
    run_app(window, |handle, window| {
        let mut app = App::default();
        if let Some(entry) = std::env::args().nth(1).as_deref().and_then(gallery::find) {
            app.update(Msg::Open(entry.id));
        }
        window.hints = Some(hints(&app.theme));
        window.background = app.theme.background;
        Kitchen { seen: Seen::of(&app), app, handle, sounds: Sounds::new(), plucked: plucked() }
    })
}

#[cfg(any(target_os = "ios", target_os = "android"))]
guipui_window::phone_main!(run);
