//! The keys a person has chosen for commands, and reading and writing them as text.

use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::str::FromStr;

use crate::event::{Key, Shortcut};
use crate::platform::is_apple;

const NAMED: [(&str, Key); 14] = [
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("enter", Key::Enter),
    ("tab", Key::Tab),
    ("escape", Key::Escape),
    ("left", Key::Left),
    ("right", Key::Right),
    ("up", Key::Up),
    ("down", Key::Down),
    ("home", Key::Home),
    ("end", Key::End),
    ("pageup", Key::PageUp),
    ("pagedown", Key::PageDown),
    ("space", Key::Space),
];

const NONE: &str = "none";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownKey(pub String);

impl Display for UnknownKey {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "there's no key called {:?}", self.0)
    }
}

impl std::error::Error for UnknownKey {}

impl FromStr for Shortcut {
    type Err = UnknownKey;

    fn from_str(words: &str) -> Result<Shortcut, UnknownKey> {
        let lower = words.trim().to_lowercase();
        let (held, key) = match lower.rsplit_once('+') {
            Some((held, "")) => (held.trim_end_matches('+'), "+"),
            Some((held, key)) => (held, key),
            None => ("", lower.as_str()),
        };
        let named = match key {
            "return" => Some(Key::Enter),
            "esc" => Some(Key::Escape),
            key => NAMED.iter().find(|(name, _)| *name == key).map(|(_, key)| *key),
        };
        let function =
            || key.strip_prefix('f')?.parse().ok().filter(|number| (1..=24).contains(number)).map(Key::Function);
        let custom = || key.strip_prefix("key ")?.parse().ok().map(Key::Custom);
        let mut letters = key.chars();
        let letter = letters.next().filter(|_| letters.next().is_none()).map(Key::Character);
        let unknown = || UnknownKey(words.to_owned());
        let mut read = Shortcut::new(named.or(letter).or_else(function).or_else(custom).ok_or_else(unknown)?);
        for modifier in held.split('+').filter(|modifier| !modifier.is_empty()) {
            read = match modifier {
                "shift" => read.shift(),
                "ctrl" | "control" => read.control(),
                "alt" | "option" => read.alt(),
                "cmd" | "command" | "meta" | "super" => read.meta(),
                _ => return Err(unknown()),
            };
        }
        Ok(read)
    }
}

impl Shortcut {
    /// With Command held on a Mac, and Control elsewhere.
    pub fn main(key: Key) -> Shortcut {
        if is_apple() { Shortcut::new(key).meta() } else { Shortcut::new(key).control() }
    }

    /// As it's written in a saved `Keymap`. To show one, print it.
    pub fn words(&self) -> String {
        let held = self.modifiers;
        let held = [(held.control, "ctrl"), (held.alt, "alt"), (held.shift, "shift"), (held.meta, "cmd")];
        let key = match self.key {
            Key::Character(letter) => letter.to_string(),
            Key::Function(number) => format!("f{number}"),
            Key::Custom(code) => format!("key {code}"),
            key => NAMED.iter().find(|(_, named)| *named == key).map_or(String::new(), |(name, _)| (*name).to_owned()),
        };
        let mut words: Vec<&str> = held.into_iter().filter(|(held, _)| *held).map(|(_, name)| name).collect();
        words.push(&key);
        words.join("+")
    }
}

impl Display for Shortcut {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let mac = is_apple();
        let held = self.modifiers;
        let signs = [(held.control, "⌃"), (held.alt, "⌥"), (held.shift, "⇧"), (held.meta, "⌘")];
        let names = [(held.control, "Ctrl+"), (held.alt, "Alt+"), (held.shift, "Shift+"), (held.meta, "Win+")];
        for (_, held) in if mac { signs } else { names }.into_iter().filter(|(held, _)| *held) {
            formatter.write_str(held)?;
        }
        let key = match self.key {
            Key::Character(letter) => return write!(formatter, "{}", letter.to_uppercase()),
            Key::Function(number) => return write!(formatter, "F{number}"),
            Key::Custom(code) => return write!(formatter, "Key {code}"),
            Key::Backspace if mac => "⌫",
            Key::Delete if mac => "⌦",
            Key::Enter if mac => "↩",
            Key::Tab if mac => "⇥",
            Key::Escape if mac => "⎋",
            Key::Left => "←",
            Key::Right => "→",
            Key::Up => "↑",
            Key::Down => "↓",
            Key::Backspace => "Backspace",
            Key::Delete => "Delete",
            Key::Enter => "Enter",
            Key::Tab => "Tab",
            Key::Escape => "Esc",
            Key::Home => "Home",
            Key::End => "End",
            Key::PageUp => "Page Up",
            Key::PageDown => "Page Down",
            Key::Space => "Space",
        };
        formatter.write_str(key)
    }
}

/// The shortcuts a person has changed, by the name of the command. Give it to `Ui::set_keymap`, and save it as the
/// text it makes: a line for each, such as `save_as = shift+cmd+s` or `text.line_start = cmd+left, home`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keymap(BTreeMap<String, Vec<Shortcut>>);

impl Keymap {
    /// None takes a command's shortcut away.
    pub fn set(&mut self, command: &str, shortcut: Option<Shortcut>) {
        self.set_all(command, shortcut);
    }

    /// Every key for a command. None at all turns its keys off.
    pub fn set_all(&mut self, command: &str, shortcuts: impl IntoIterator<Item = Shortcut>) {
        self.0.insert(command.to_owned(), shortcuts.into_iter().collect());
    }

    /// Back to its usual keys.
    pub fn reset(&mut self, command: &str) {
        self.0.remove(command);
    }

    pub fn get(&self, command: &str) -> Option<Option<Shortcut>> {
        self.all(command).map(|shortcuts| shortcuts.first().copied())
    }

    pub fn all(&self, command: &str) -> Option<&[Shortcut]> {
        self.0.get(command).map(Vec::as_slice)
    }

    pub(crate) fn has(&self, shortcut: &Shortcut) -> bool {
        self.0.values().any(|chosen| chosen.contains(shortcut))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn over(&self, command: &str, usual: Option<Shortcut>) -> Option<Shortcut> {
        self.get(command).unwrap_or(usual)
    }

    /// Leaves out any line that makes no sense, so one bad line in a file doesn't lose the rest.
    pub fn parse(text: &str) -> Keymap {
        let line = |line: &str| {
            let (command, words) = line.split_once('=')?;
            let words = words.trim();
            let read = words.split(", ").map(|words| words.trim().parse().ok());
            let shortcuts = if words == NONE { Some(Vec::new()) } else { read.collect() };
            Some((command.trim().to_owned(), shortcuts?)).filter(|(command, _)| !command.is_empty())
        };
        Keymap(text.lines().filter_map(line).collect())
    }
}

impl Display for Keymap {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        for (command, shortcuts) in &self.0 {
            let words: Vec<String> = shortcuts.iter().map(Shortcut::words).collect();
            writeln!(formatter, "{command} = {}", if words.is_empty() { NONE.to_owned() } else { words.join(", ") })?;
        }
        Ok(())
    }
}
