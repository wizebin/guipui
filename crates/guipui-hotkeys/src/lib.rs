//! Shortcuts that work whatever application is in front. For macOS, Windows, and Linux with X11 but not Wayland.
//!
//! ```no_run
//! use guipui::event::{Key, Shortcut};
//! use guipui_hotkeys::Hotkeys;
//!
//! let mut hotkeys = Hotkeys::new(|name| println!("{name} was pressed"))?;
//! let refused = hotkeys.set([("capture", Shortcut::main(Key::Character('4')).alt().shift())]);
//! for (name, why) in refused {
//!     eprintln!("{name}: {why}");
//! }
//! # Ok::<(), guipui_hotkeys::Refused>(())
//! ```
//!
//! Letters are where a US keyboard has them on macOS, whatever the person's own layout.

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fmt::{Display, Formatter};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

use global_hotkey::hotkey::HotKey;
use global_hotkey::{Error, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use guipui::event::{Key, Shortcut};

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refused {
    Taken,
    /// Without Control, Alt or Command it would stop that key from typing in every application.
    NeedsModifier,
    /// Wayland lets no application do this, and neither does Linux with no display.
    Unsupported,
    UnknownKey,
    Failed(String),
}

impl Display for Refused {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Taken => formatter.write_str("it's already in use"),
            Refused::NeedsModifier => formatter.write_str("it needs Control, Alt or Command with it"),
            Refused::Unsupported => formatter.write_str("this desktop doesn't allow it"),
            Refused::UnknownKey => formatter.write_str("that key can't be used"),
            Refused::Failed(why) => formatter.write_str(why),
        }
    }
}

impl std::error::Error for Refused {}

impl From<Error> for Refused {
    fn from(error: Error) -> Refused {
        match error {
            Error::AlreadyRegistered(_) => Refused::Taken,
            other => Refused::Failed(other.to_string()),
        }
    }
}

type Pressed = Arc<dyn Fn(&str) + Send + Sync>;

static LISTENING: Mutex<Option<HashMap<u32, (String, Pressed)>>> = Mutex::new(None);
static HANDLER: Once = Once::new();

fn listening() -> MutexGuard<'static, Option<HashMap<u32, (String, Pressed)>>> {
    LISTENING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn heard(event: GlobalHotKeyEvent) {
    if event.state != HotKeyState::Pressed {
        return;
    }
    let found = listening().as_ref().and_then(|all| all.get(&event.id).cloned());
    if let Some((name, pressed)) = found {
        pressed(&name);
    }
}

/// Asked first because the library underneath says nothing when it can't.
fn supported() -> bool {
    let set = |name: &str| env::var_os(name).is_some_and(|value| !value.is_empty());
    cfg!(any(target_os = "macos", windows)) || (set("DISPLAY") && !set("WAYLAND_DISPLAY"))
}

pub fn check(shortcut: &Shortcut) -> Result<(), Refused> {
    hotkey(shortcut).map(|_| ())
}

fn hotkey(shortcut: &Shortcut) -> Result<HotKey, Refused> {
    let held = shortcut.modifiers;
    if !(held.control || held.alt || held.meta || matches!(shortcut.key, Key::Function(_))) {
        return Err(Refused::NeedsModifier);
    }
    // A plus sign is the shifted form of this key, which has no name of its own.
    let shortcut = match shortcut.key {
        Key::Character('+') => Shortcut { key: Key::Character('='), ..shortcut.shift() },
        _ => *shortcut,
    };
    shortcut.words().parse().map_err(|_| Refused::UnknownKey)
}

/// Make it on the thread the window's events arrive on, once they do, such as in `Hooks::idle`. Dropping it stops
/// listening.
pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    pressed: Pressed,
    wanted: BTreeMap<String, Shortcut>,
    held: BTreeMap<String, HotKey>,
    paused: bool,
    not_send: PhantomData<*const ()>,
}

impl Hotkeys {
    /// `pressed` is given the name each time, and on Linux from another thread. Send a message from it and wake the
    /// window.
    pub fn new(pressed: impl Fn(&str) + Send + Sync + 'static) -> Result<Hotkeys, Refused> {
        if !supported() {
            return Err(Refused::Unsupported);
        }
        let manager = GlobalHotKeyManager::new()?;
        HANDLER.call_once(|| GlobalHotKeyEvent::set_event_handler(Some(heard)));
        Ok(Hotkeys {
            manager,
            pressed: Arc::new(pressed),
            wanted: BTreeMap::new(),
            held: BTreeMap::new(),
            paused: false,
            not_send: PhantomData,
        })
    }

    /// Listens for these and no others, and gives back those that it can't.
    ///
    /// The system's own, such as `⇧⌘4` on macOS, may be accepted and yet never arrive.
    pub fn set<Name: Into<String>>(
        &mut self,
        wanted: impl IntoIterator<Item = (Name, Shortcut)>,
    ) -> Vec<(String, Refused)> {
        self.wanted = wanted.into_iter().map(|(name, shortcut)| (name.into(), shortcut)).collect();
        if self.paused { Vec::new() } else { self.listen() }
    }

    /// Lets every key through while true. Pause while a person is choosing a shortcut (`Ui::takes_shortcuts`), or
    /// the old one acts instead of being heard. Gives back what can't be listened for any more once it goes on.
    pub fn pause(&mut self, paused: bool) -> Vec<(String, Refused)> {
        if paused == self.paused {
            return Vec::new();
        }
        self.paused = paused;
        if paused {
            self.stop(|_, _| true);
            return Vec::new();
        }
        self.listen()
    }

    fn listen(&mut self) -> Vec<(String, Refused)> {
        let wanted = self.wanted.clone();
        self.stop(|name, held| wanted.get(name).and_then(|shortcut| hotkey(shortcut).ok()) != Some(held));
        let fresh = wanted.into_iter().filter(|(name, _)| !self.held.contains_key(name)).collect::<Vec<_>>();
        fresh
            .into_iter()
            .filter_map(|(name, shortcut)| Some((name.clone(), self.hold(name, &shortcut).err()?)))
            .collect()
    }

    fn hold(&mut self, name: String, shortcut: &Shortcut) -> Result<(), Refused> {
        let hotkey = hotkey(shortcut)?;
        // Windows would let one application have it twice, and only one would be told.
        if listening().as_ref().is_some_and(|all| all.contains_key(&hotkey.id())) {
            return Err(Refused::Taken);
        }
        self.manager.register(hotkey)?;
        listening().get_or_insert_default().insert(hotkey.id(), (name.clone(), self.pressed.clone()));
        self.held.insert(name, hotkey);
        Ok(())
    }

    fn stop(&mut self, unwanted: impl Fn(&str, HotKey) -> bool) {
        let manager = &self.manager;
        self.held.retain(|name, hotkey| {
            let keep = !unwanted(name, *hotkey);
            if !keep {
                manager.unregister(*hotkey).ok();
                if let Some(all) = listening().as_mut() {
                    all.remove(&hotkey.id());
                }
            }
            keep
        });
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.stop(|_, _| true);
    }
}

#[cfg(test)]
mod tests {
    use guipui::event::{Key, Shortcut};

    use super::{Refused, check, hotkey};

    #[test]
    fn every_key_that_can_be_chosen_can_be_listened_for() {
        let letters = "abcdefghijklmnopqrstuvwxyz0123456789`-=[]\\;',./+".chars().map(Key::Character);
        let named = [
            Key::Backspace,
            Key::Delete,
            Key::Enter,
            Key::Tab,
            Key::Escape,
            Key::Left,
            Key::Right,
            Key::Up,
            Key::Down,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Space,
        ];
        let mut ids = Vec::new();
        for key in letters.chain(named).chain((1..=20).map(Key::Function)) {
            let shortcut = Shortcut::new(key).control().alt();
            let made = hotkey(&shortcut).unwrap_or_else(|why| panic!("{shortcut}: {why}"));
            assert!(!ids.contains(&made.id()), "{shortcut} is the same as another");
            ids.push(made.id());
        }
    }

    #[test]
    fn keys_that_would_stop_typing_or_do_not_exist_are_refused() {
        let letter = Shortcut::new(Key::Character('a'));
        assert_eq!(check(&letter), Err(Refused::NeedsModifier));
        assert_eq!(check(&letter.shift()), Err(Refused::NeedsModifier));
        assert_eq!(check(&Shortcut::new(Key::Character('é')).control()), Err(Refused::UnknownKey));
        assert_eq!(check(&Shortcut::new(Key::Function(5))), Ok(()));
    }
}
