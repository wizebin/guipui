#[cfg_attr(any(target_arch = "wasm32", target_os = "ios", target_os = "android"), path = "tray/none.rs")]
pub(crate) mod system;

use guipui::geometry::Rect;
use guipui::menu::Menu;
use guipui::ui::Ui;

use crate::Icon;

#[derive(Clone, Debug, PartialEq)]
pub struct Tray {
    /// Shown about 18 points high, so draw it at least twice that.
    pub icon: Icon,
    /// macOS colours the icon to suit the menu bar, and only its transparency counts.
    pub template: bool,
    pub name: String,
    pub words: Option<String>,
    /// Its commands run even while a dialog is open in the window.
    pub menu: Option<Menu>,
    /// Tells `App::tray` of a press rather than opening the menu, which moves to the other mouse button.
    pub hears_presses: bool,
}

impl Tray {
    pub fn new(name: impl Into<String>, icon: Icon) -> Tray {
        Tray { icon, template: false, name: name.into(), words: None, menu: None, hears_presses: false }
    }

    pub fn template(mut self) -> Tray {
        self.template = true;
        self
    }

    pub fn words(mut self, words: Option<String>) -> Tray {
        self.words = words;
        self
    }

    pub fn menu(mut self, menu: Menu) -> Tray {
        self.menu = Some(menu);
        self
    }

    pub fn hears_presses(mut self) -> Tray {
        self.hears_presses = true;
        self
    }

    pub(crate) fn hint(&self) -> String {
        match &self.words {
            Some(words) if cfg!(windows) => format!("{} {words}", self.name),
            _ => self.name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum TrayEvent {
    Pressed(Option<Rect>),
    Refused(String),
}

pub type OnTray<M> = Box<dyn FnMut(&mut Ui<M>, TrayEvent)>;
