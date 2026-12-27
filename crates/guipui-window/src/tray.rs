#[cfg_attr(target_arch = "wasm32", path = "tray/none.rs")]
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
    pub menu: Option<Menu>,
}

impl Tray {
    pub fn new(name: impl Into<String>, icon: Icon) -> Tray {
        Tray { icon, template: false, name: name.into(), words: None, menu: None }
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
