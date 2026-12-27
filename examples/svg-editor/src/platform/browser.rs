use guipui::file::File;
use guipui::keymap::Keymap;
use guipui::platform::{MemoryClipboard, Platform};
use guipui::ui::Ui;
use guipui_window::Waker;
use guipui_window::app::Handle;
use guipui_window::dialog::Dialog;
use guipui_window::web::INTER;
use resvg::usvg::fontdb::Database;

use crate::app::Msg;
use crate::app::documents::{Chosen, Saving};
use crate::render::{Studio, Typefaces};

pub const BROWSER: bool = true;
/// Inter has no angle sign.
pub const ANGLE: &str = "°";
const SAMPLE: &[u8] = include_bytes!("../../samples/harbour.svg");

pub type Incoming = fn(&mut Ui<Msg>) -> Vec<Msg>;

/// Stands in for every family, as a page can't use the system's fonts.
pub fn load_fonts(database: &mut Database) {
    database.load_font_data(INTER.to_vec());
    let family = database.faces().next().and_then(|face| face.families.first()).map(|(name, _)| name.clone());
    let Some(family) = family else { return };
    database.set_serif_family(&family);
    database.set_sans_serif_family(&family);
    database.set_cursive_family(&family);
    database.set_fantasy_family(&family);
    database.set_monospace_family(&family);
}

pub fn clipboard() -> impl Platform + 'static {
    MemoryClipboard::default()
}

pub fn studio(typefaces: Typefaces, _handle: &Handle<Msg>) -> Studio {
    Studio::here(typefaces)
}

pub fn first_file() -> Option<File> {
    Some(File::held("harbour.svg", SAMPLE))
}

pub fn listen(_handle: &Handle<Msg>) -> Incoming {
    |_| Vec::new()
}

pub fn saved_shortcuts() -> Keymap {
    Keymap::default()
}

pub fn save_shortcuts(_keymap: &Keymap) {}

pub fn save(dialog: Dialog, saving: Saving, text: String, waker: &Waker, handle: Handle<Msg>) {
    dialog.save(waker, text.clone().into_bytes(), move |saved| {
        handle.send(Msg::Chosen(match saved {
            Ok(Some(file)) => Chosen::Saved { file, saving, text },
            Ok(None) => Chosen::Nothing,
            Err(problem) => Chosen::Unsaved(problem.to_string()),
        }));
    });
}
