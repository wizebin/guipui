use guipui::command::{Command, CommandInfo};
use guipui::event::{Key, Shortcut};
use guipui::keymap::Keymap;

use crate::app::Msg;

pub const CAN_LISTEN: bool = cfg!(any(target_os = "macos", windows));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Area,
    Window,
    Everything,
    Gif,
}

impl Quick {
    pub const ALL: [Quick; 4] = [Quick::Area, Quick::Window, Quick::Everything, Quick::Gif];

    pub fn name(self) -> &'static str {
        match self {
            Quick::Area => "area",
            Quick::Window => "window",
            Quick::Everything => "everything",
            Quick::Gif => "gif",
        }
    }

    pub fn named(name: &str) -> Option<Quick> {
        Quick::ALL.into_iter().find(|quick| quick.name() == name)
    }

    pub fn title(self) -> &'static str {
        match self {
            Quick::Area => "Take an area",
            Quick::Window => "Take a window",
            Quick::Everything => "Take everything",
            Quick::Gif => "Record a GIF",
        }
    }

    fn usual(self) -> Shortcut {
        let letter = match self {
            Quick::Area => 'a',
            Quick::Window => 'w',
            Quick::Everything => 'e',
            Quick::Gif => 'g',
        };
        Shortcut::main(Key::Character(letter)).alt().shift()
    }

    pub fn shortcut(self, keymap: &Keymap) -> Option<Shortcut> {
        keymap.over(self.name(), Some(self.usual()))
    }

    pub fn info(self) -> CommandInfo {
        Command::simple(self.name(), "", Msg::Quick(self)).title(self.title()).shortcut(self.usual()).info()
    }
}
