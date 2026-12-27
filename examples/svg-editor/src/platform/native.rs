use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

use guipui::file::File;
use guipui::keymap::Keymap;
use guipui::platform::Platform;
use guipui::ui::Ui;
use guipui_host::clipboard::SystemClipboard;
use guipui_mcp::{Mcp, Status};
use guipui_window::Waker;
use guipui_window::app::Handle;
use guipui_window::dialog::Dialog;
use resvg::usvg::fontdb::Database;

use crate::app::Msg;
use crate::app::documents::{Chosen, Saving};
use crate::render::{Studio, Typefaces};

pub const BROWSER: bool = false;
pub const ANGLE: &str = "∠";
const ABOUT: &str = "An SVG editor. Ids come from list_shapes and stay the same while the drawing is open. Places and \
sizes are in the drawing's own units, growing right and down, and list_shapes gives the page's. Every change is one step \
that the person can undo. Use ui_picture to see how it looks.";

pub type Incoming = Box<dyn FnMut(&mut Ui<Msg>) -> Vec<Msg> + Send + Sync>;

pub fn load_fonts(database: &mut Database) {
    database.load_system_fonts();
}

pub fn clipboard() -> impl Platform + 'static {
    SystemClipboard
}

pub fn studio(typefaces: Typefaces, handle: &Handle<Msg>) -> Studio {
    let handle = handle.clone();
    Studio::threaded(typefaces, move || handle.wake())
}

pub fn first_file() -> Option<File> {
    env::args_os().skip(1).find(|argument| argument != "--mcp").map(File::at)
}

fn shortcuts_file() -> Option<PathBuf> {
    #[cfg(windows)]
    let folder = env::var_os("APPDATA").map(|roaming| PathBuf::from(roaming).join("guipui-svg-editor").join("config"));
    #[cfg(target_os = "macos")]
    let folder = env::home_dir().map(|home| home.join("Library/Application Support/guipui-svg-editor"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let folder = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|config| config.is_absolute())
        .or_else(|| Some(env::home_dir()?.join(".config")))
        .map(|config| config.join("guipui-svg-editor"));
    folder.map(|folder| folder.join("shortcuts.txt"))
}

pub fn saved_shortcuts() -> Keymap {
    let saved = shortcuts_file().and_then(|path| fs::read_to_string(path).ok());
    Keymap::parse(&saved.unwrap_or_default())
}

pub fn save_shortcuts(keymap: &Keymap) {
    let Some(path) = shortcuts_file() else { return };
    let write = || -> io::Result<()> {
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(&path, keymap.to_string())
    };
    if let Err(error) = write() {
        eprintln!("the shortcuts weren't saved: {error}");
    }
}

fn told(status: Status) -> Msg {
    Msg::Clients { names: status.clients.into_iter().map(|client| client.name).collect(), finished: status.finished }
}

pub fn listen(handle: &Handle<Msg>) -> Incoming {
    let handle = handle.clone();
    let mcp = Mcp::new("svg-editor").version(env!("CARGO_PKG_VERSION")).instructions(ABOUT).on_change(told);
    mcp.start(move || handle.wake())
}

pub fn save(dialog: Dialog, saving: Saving, _text: String, waker: &Waker, handle: Handle<Msg>) {
    dialog.save_place(waker, move |path| {
        handle.send(Msg::Chosen(path.map_or(Chosen::Nothing, |path| Chosen::Save(path, saving))));
    });
}
