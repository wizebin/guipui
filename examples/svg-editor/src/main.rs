#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use guipui::element::Element;
use guipui::file::File;
use guipui::ui::Ui;
use guipui_window::app::{Handle, run_app};
use guipui_window::dialog::Dialog;
use guipui_window::{Closing, NATIVE_MENUS, Request, RunError, Window};

use svg_editor::app::documents::{Chosen, Errand, Saving};
use svg_editor::app::{App, Msg};
use svg_editor::platform;
use svg_editor::render::Typefaces;
use svg_editor::view::menus::menus;
use svg_editor::view::{theme_of, view};

struct Desk {
    app: App,
    handle: Handle<Msg>,
    incoming: platform::Incoming,
    title: String,
    changed: bool,
}

fn ask(title: &str) -> Dialog {
    Dialog::new().title(title).kind("SVG drawings", &["svg"])
}

impl Desk {
    fn run(&self, errand: Errand) {
        let handle = self.handle.clone();
        let chosen = move |chosen: Option<Chosen>| handle.send(Msg::Chosen(chosen.unwrap_or(Chosen::Nothing)));
        let Some(waker) = self.handle.waker() else { return };
        match errand {
            Errand::AskOpen => ask("Open").open(waker, move |file| chosen(file.map(Chosen::Open))),
            Errand::AskImport => ask("Import").open_many(waker, move |files| {
                chosen(Some(files).filter(|files| !files.is_empty()).map(Chosen::Import));
            }),
            Errand::AskSave { name, saving } => {
                let title = if saving == Saving::Drawing { "Save" } else { "Save selection" };
                let text = self.app.text_of(&saving);
                platform::save(ask(title).name(name), saving, text, waker, self.handle.clone());
            }
            Errand::SaveShortcuts => platform::save_shortcuts(&self.app.keymap),
            Errand::Close => self.handle.request(Request::Close),
        }
    }

    fn tell(&mut self, message: Msg) {
        self.changed |= self.app.update(message);
        for errand in std::mem::take(&mut self.app.errands) {
            self.run(errand);
        }
    }
}

impl guipui_window::app::App for Desk {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view(&self.app)
    }

    fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
        self.tell(message);
    }

    fn show(&mut self, ui: &mut Ui<Msg>) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        ui.set_keymap(self.app.keymap.clone());
        ui.set_root(self.view());
        if ui.focused().is_none() {
            ui.focus_key("canvas");
        }
        let title = self.app.title();
        if self.title != title {
            self.title.clone_from(&title);
            self.handle.request(Request::Title(title));
        }
    }

    /// Nothing says when an element is given a new size, so it's looked up whenever the window has a moment.
    fn idle(&mut self, ui: &mut Ui<Msg>) -> bool {
        let density = ui.pixel_snap().unwrap_or(1.0);
        let canvas = ui.rect_of("canvas").unwrap_or_default();
        self.changed |= self.app.look_at(canvas, density);
        self.changed |= self.app.collect();
        self.changed
    }

    fn incoming(&mut self, ui: &mut Ui<Msg>) -> Vec<Msg> {
        (self.incoming)(ui)
    }

    fn dropped(&mut self, file: File, _ui: &mut Ui<Msg>) {
        self.tell(Msg::Dropped(file));
    }

    fn close_requested(&mut self, _why: Closing, _ui: &mut Ui<Msg>) -> bool {
        self.changed = true;
        self.app.may_close()
    }
}

fn make(handle: Handle<Msg>, window: &mut Window) -> Desk {
    let typefaces = Typefaces::system();
    let studio = platform::studio(typefaces.clone(), &handle);
    let mut app = App::new(typefaces, studio, platform::clipboard());
    if let Some(file) = platform::first_file() {
        app.open_file(file);
    }
    app.keymap = platform::saved_shortcuts();
    app.native_menus = NATIVE_MENUS;
    app.refresh();
    (window.title, window.background) = (app.title(), theme_of(&app).surface);
    Desk { title: app.title(), app, incoming: platform::listen(&handle), handle, changed: true }
}

fn main() -> Result<(), RunError> {
    run_app(Window { width: 1360, height: 860, menus: menus(), ..Window::default() }, make)
}
