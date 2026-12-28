//! Menus of commands, for a menu bar or a tray.

use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: Arc<str>,
    pub entries: Vec<Entry>,
    pub is_help: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Entry {
    Command(Arc<str>),
    Separator,
    Menu(Menu),
}

impl Menu {
    pub fn new(title: impl Into<Arc<str>>) -> Menu {
        Menu { title: title.into(), entries: Vec::new(), is_help: false }
    }

    /// Has macOS put a search of the menus in it, and the Window menu before it.
    pub fn help(mut self) -> Menu {
        self.is_help = true;
        self
    }

    /// A line for the command of this name. Its title, shortcut and tick are the command's.
    pub fn command(mut self, name: impl Into<Arc<str>>) -> Menu {
        self.entries.push(Entry::Command(name.into()));
        self
    }

    pub fn commands<Name: Into<Arc<str>>>(mut self, names: impl IntoIterator<Item = Name>) -> Menu {
        self.entries.extend(names.into_iter().map(|name| Entry::Command(name.into())));
        self
    }

    pub fn separator(mut self) -> Menu {
        self.entries.push(Entry::Separator);
        self
    }

    pub fn menu(mut self, menu: Menu) -> Menu {
        self.entries.push(Entry::Menu(menu));
        self
    }
}
