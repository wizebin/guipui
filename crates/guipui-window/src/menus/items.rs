use std::collections::HashMap;
use std::sync::Arc;

use guipui::command::CommandInfo;
use guipui::event::{Key, Shortcut};
use guipui::menu::{Entry, Menu};
use guipui::ui::Ui;
use muda::accelerator::{Accelerator, Key as MenuKey, KeyAccelerator, Modifiers};
use muda::{CheckMenuItem, IsMenuItem, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

const COMMAND: &str = "guipui.command.";
const APART: &str = "guipui.apart.";
pub(crate) const QUIT: &str = "guipui.quit";

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Chosen {
    Command(String),
    /// From a menu that isn't the window's, so a dialog open there doesn't keep it back.
    Apart(String),
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
struct Look {
    title: String,
    enabled: bool,
    checked: Option<bool>,
    shortcut: Option<Shortcut>,
}

enum Line {
    Plain(MenuItem),
    Ticked(CheckMenuItem),
}

struct Item {
    command: Arc<str>,
    menu: Submenu,
    shown: Line,
    key: Option<Shortcut>,
    look: Option<Look>,
    apart: bool,
}

#[derive(Default)]
pub(crate) struct Items {
    items: Vec<Item>,
    apart: bool,
}

/// A letter on its own can't be a menu's key, as the menu would take it from every text field.
fn fits_a_menu(shortcut: &Shortcut) -> bool {
    let held = shortcut.modifiers;
    held.control || held.meta || matches!(shortcut.key, Key::Function(_))
}

fn modifiers(shortcut: &Shortcut) -> Modifiers {
    let held = shortcut.modifiers;
    let wanted = [
        (held.shift, Modifiers::SHIFT),
        (held.control, Modifiers::CONTROL),
        (held.alt, Modifiers::ALT),
        (held.meta, Modifiers::META),
    ];
    wanted.into_iter().filter(|(held, _)| *held).fold(Modifiers::empty(), |all, (_, one)| all | one)
}

fn set_shortcut(line: &Line, shortcut: &Shortcut) {
    let set = match shortcut.key {
        Key::Character(letter) => {
            let key = Some(KeyAccelerator::new(modifiers(shortcut), MenuKey::Character(letter.into())));
            match line {
                Line::Plain(item) => item.set_key_accelerator(key),
                Line::Ticked(item) => item.set_key_accelerator(key),
            }
        }
        _ => {
            let key = shortcut.words().parse::<Accelerator>().ok();
            match line {
                Line::Plain(item) => item.set_accelerator(key),
                Line::Ticked(item) => item.set_accelerator(key),
            }
        }
    };
    // A key the system can't show still works, as it arrives like any other.
    set.ok();
}

impl Line {
    fn new(command: &str, ticked: bool, apart: bool) -> Line {
        let id = format!("{}{command}", if apart { APART } else { COMMAND });
        if ticked {
            Line::Ticked(CheckMenuItem::with_id(id, "", false, false, None))
        } else {
            Line::Plain(MenuItem::with_id(id, "", false, None))
        }
    }

    fn item(&self) -> &dyn IsMenuItem {
        match self {
            Line::Plain(item) => item,
            Line::Ticked(item) => item,
        }
    }

    fn text(&self) -> String {
        match self {
            Line::Plain(item) => item.text(),
            Line::Ticked(item) => item.text(),
        }
    }

    fn write(&self, title: &str, look: &Look) {
        match self {
            Line::Plain(item) => {
                item.set_text(title);
                item.set_enabled(look.enabled);
            }
            Line::Ticked(item) => {
                item.set_text(title);
                item.set_enabled(look.enabled);
                item.set_checked(look.checked.unwrap_or(false));
            }
        }
    }
}

impl Item {
    fn replace(&mut self, ticked: bool) {
        let place = self.menu.items().iter().position(|item| item.id() == self.shown.item().id());
        let line = Line::new(&self.command, ticked, self.apart);
        self.menu.remove(self.shown.item()).ok();
        self.menu.insert(line.item(), place.unwrap_or(0)).ok();
        self.shown = line;
    }
}

fn filled(menu: &Menu, apart: bool, items: &mut Vec<Item>) -> Submenu {
    let shown = Submenu::new(escaped(&menu.title), true);
    for entry in &menu.entries {
        match entry {
            Entry::Command(name) => {
                let line = Line::new(name, false, apart);
                shown.append(line.item()).ok();
                let (command, menu) = (name.clone(), shown.clone());
                items.push(Item { command, menu, shown: line, key: None, look: None, apart });
            }
            Entry::Menu(inner) => {
                shown.append(&filled(inner, apart, items)).ok();
            }
            _ => {
                shown.append(&PredefinedMenuItem::separator()).ok();
            }
        }
    }
    shown
}

/// `&` marks the letter that opens a menu with Alt.
fn escaped(title: &str) -> String {
    title.replace('&', "&&")
}

pub(crate) fn listen(send: impl Fn(Chosen) + Send + Sync + 'static) {
    let before = MenuEvent::set_event_handler(None);
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let id = event.id.as_ref();
        if id == QUIT {
            send(Chosen::Quit);
        } else if let Some(name) = id.strip_prefix(COMMAND) {
            send(Chosen::Command(name.to_owned()));
        } else if let Some(name) = id.strip_prefix(APART) {
            send(Chosen::Apart(name.to_owned()));
        } else if let Some(before) = &before {
            before(event);
        }
    })));
}

impl Items {
    /// For a menu that isn't the window's.
    #[cfg(feature = "tray")]
    pub fn apart() -> Items {
        Items { apart: true, ..Items::default() }
    }

    pub fn fill(&mut self, menu: &Menu) -> Submenu {
        filled(menu, self.apart, &mut self.items)
    }

    /// The system ticks and unticks an item by itself when it's chosen, so what it shows can't be relied on after.
    pub fn forget(&mut self, command: &str) {
        self.items.iter_mut().filter(|item| *item.command == *command).for_each(|item| item.look = None);
    }

    pub fn update<M: Clone + 'static>(&mut self, ui: &mut Ui<M>) {
        if self.items.is_empty() {
            return;
        }
        let commands = if self.apart { ui.commands_apart() } else { ui.commands() };
        let known: HashMap<&str, &CommandInfo> = commands.iter().map(|info| (&*info.name, info)).collect();
        let choosing = ui.takes_shortcuts();
        for item in &mut self.items {
            let info = known.get(&*item.command);
            let shortcut = info.and_then(|info| info.shortcut);
            let edits = shortcut.is_some_and(|shortcut| ui.text_takes(&shortcut));
            let look = Look {
                title: info.map_or_else(|| item.shown.text(), |info| escaped(&info.title)),
                enabled: edits || info.is_some_and(|info| info.unavailable.is_none() && info.runs_alone()),
                checked: info.and_then(|info| info.checked),
                // The system would run the command, and whoever is choosing a shortcut would never hear the key.
                shortcut: shortcut.filter(|shortcut| !choosing && fits_a_menu(shortcut)),
            };
            if item.look.as_ref() == Some(&look) {
                continue;
            }
            // On macOS muda never takes a shortcut off an item, so another takes its place.
            let stale = item.key.is_some() && item.key != look.shortcut;
            if stale || look.checked.is_some() != matches!(item.shown, Line::Ticked(_)) {
                item.replace(look.checked.is_some());
                item.key = None;
            }
            if item.key != look.shortcut {
                look.shortcut.inspect(|shortcut| set_shortcut(&item.shown, shortcut));
                item.key = look.shortcut;
            }
            let title = if look.title.is_empty() { &*item.command } else { &look.title };
            item.shown.write(title, &look);
            item.look = Some(look);
        }
    }
}
