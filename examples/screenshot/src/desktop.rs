mod folder;
mod shell;
pub mod system;
mod tray;

use std::path::PathBuf;
use std::sync::Arc;

use directories::{ProjectDirs, UserDirs};
use guipui::element::Element;
#[cfg(any(target_os = "macos", windows))]
use guipui::event::Shortcut;
use guipui::paint::Color;
use guipui::paint::display::Hints;
use guipui::ui::Ui;
#[cfg(any(target_os = "macos", windows))]
use guipui_hotkeys::Hotkeys;
use guipui_window::app::run_app;
use guipui_window::multi_window::Windows;
use guipui_window::tray::TrayEvent;
use guipui_window::{RawInput, Request, RunError, Window};

use crate::app::{App, Msg, PANEL};
use crate::capture::Capture;
use crate::capture::fake::Fake;
#[cfg(any(target_os = "macos", windows))]
use crate::capture::screen::Screen;
use crate::desktop::folder::system_folder;
use crate::desktop::shell::{Post, Shell};
use crate::desktop::system::{Computer, Pretend, System};
use crate::desktop::tray::tray;
use crate::settings::Settings;
#[cfg(any(target_os = "macos", windows))]
use crate::shortcuts::Quick;
use crate::view::view;

const DEMO: &str = "SCREENSHOT_DEMO";
const OPEN: &str = "SCREENSHOT_OPEN";
const HAS_TRAY: bool = cfg!(any(target_os = "macos", windows));

#[cfg(any(target_os = "macos", windows))]
fn real_capture() -> Arc<dyn Capture> {
    Arc::new(Screen)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn real_capture() -> Arc<dyn Capture> {
    eprintln!("Taking the real screen works on macOS and Windows only, so this is the made-up desktop.");
    Arc::new(Fake::single().moving())
}

fn demo_capture() -> Arc<dyn Capture> {
    Arc::new(Fake::over(real_capture().displays()).moving())
}

fn start(post: Post) -> Shell {
    let demo = std::env::var_os(DEMO).map(PathBuf::from);
    let folders = ProjectDirs::from("", "", "guipui-screenshot");
    let kept_in = demo.clone().or_else(|| folders.map(|folders| folders.config_dir().to_owned()));
    let settings_path = kept_in.unwrap_or_default().join("settings.json");
    let (capture, system, saves_in): (Arc<dyn Capture>, Box<dyn System>, PathBuf) = match demo {
        Some(folder) => (demo_capture(), Box::new(Pretend), folder),
        None => (real_capture(), Box::new(Computer { waker: post.waker().cloned() }), system_folder()),
    };
    let mut app = App::new(capture, Settings::load(&settings_path), saves_in);
    app.home = UserDirs::new().map(|user| user.home_dir().to_owned());
    app.has_tray = HAS_TRAY;
    Shell::new(app, system, post, settings_path)
}

#[cfg(any(target_os = "macos", windows))]
fn make_hotkeys(post: &Post) -> Option<Hotkeys> {
    let post = post.clone();
    let made = Hotkeys::new(move |name| {
        if let Some(quick) = Quick::named(name) {
            post.send(Msg::Quick(quick));
        }
    });
    made.inspect_err(|error| eprintln!("Shortcuts won't work from other applications: {error}")).ok()
}

struct Around {
    shell: Shell,
    words: Option<String>,
    #[cfg(any(target_os = "macos", windows))]
    hotkeys: Option<Hotkeys>,
    #[cfg(any(target_os = "macos", windows))]
    listening: Vec<(Quick, Shortcut)>,
}

impl Around {
    #[cfg(any(target_os = "macos", windows))]
    fn listen(&mut self, ui: &Ui<Msg>) -> bool {
        let Some(hotkeys) = &mut self.hotkeys else { return false };
        let shell = &mut self.shell;
        // While one is being chosen, the old ones have to reach the panel as any other key does.
        let choosing = ui.takes_shortcuts();
        let mut refused = hotkeys.pause(choosing);
        let wanted = shell.app.shortcuts();
        if choosing || (wanted == self.listening && refused.is_empty()) {
            return false;
        }
        if wanted != self.listening {
            refused = hotkeys.set(wanted.iter().map(|(quick, shortcut)| (quick.name(), *shortcut)));
        }
        self.listening = wanted;
        let named = refused.into_iter().filter_map(|(name, why)| Some((Quick::named(&name)?, why.to_string())));
        shell.update(Msg::Unheard(named.collect()));
        true
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    fn listen(&mut self, _ui: &Ui<Msg>) -> bool {
        false
    }
}

impl guipui_window::app::App for Around {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view(&self.shell.app)
    }

    fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
        self.shell.update(message);
    }

    fn opened(&mut self, ui: &mut Ui<Msg>) {
        ui.set_hints(Some(Hints::default()));
        self.shell.start();
        #[cfg(any(target_os = "macos", windows))]
        {
            self.hotkeys = make_hotkeys(&self.shell.post);
        }
        if !self.shell.app.has_tray {
            self.shell.tray_pressed(None);
        } else if std::env::var_os(OPEN).is_some() {
            self.shell.post.request(Request::PressTray);
        }
    }

    fn idle(&mut self, ui: &mut Ui<Msg>) -> bool {
        let changed = self.listen(ui);
        let words = self.shell.app.tray_words();
        if self.shell.app.has_tray && words != self.words {
            self.shell.post.request(Request::Tray(Some(tray(words.clone()))));
            self.words = words;
        }
        changed
    }

    fn windows(&mut self, windows: &mut Windows<Msg>) {
        self.shell.cover(windows);
    }

    fn tray(&mut self, event: TrayEvent, _ui: &mut Ui<Msg>) {
        match event {
            TrayEvent::Refused(why) => {
                eprintln!("The tray icon couldn't be made: {why}");
                self.shell.app.has_tray = false;
                self.shell.tray_pressed(None);
            }
            TrayEvent::Pressed(place) => self.shell.tray_pressed(place),
            _ => {}
        }
    }

    fn raw(&mut self, input: &RawInput, ui: &mut Ui<Msg>) -> bool {
        if *input == RawInput::Focus(false) && self.shell.blurred() {
            self.show(ui);
        }
        false
    }
}

pub fn run() -> Result<(), RunError> {
    let window = Window {
        title: "Screenshot".to_owned(),
        width: PANEL.width as u32,
        height: PANEL.height as u32,
        background: Color::TRANSPARENT,
        transparent: true,
        decorated: false,
        resizable: false,
        on_top: true,
        visible: false,
        in_dock: false,
        tray: HAS_TRAY.then(|| tray(None)),
        ..Window::default()
    };
    run_app(window, |handle, _window| Around {
        shell: start(handle),
        words: None,
        #[cfg(any(target_os = "macos", windows))]
        hotkeys: None,
        #[cfg(any(target_os = "macos", windows))]
        listening: Vec::new(),
    })
}
