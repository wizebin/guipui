//! Preferences on Linux, which the desktop's settings portal tells over D-Bus. A desktop without one has none.

use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use guipui::platform::Preferences;
use winit::event_loop::EventLoopProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

use crate::Wake;
use crate::system::wayland::address_of;

const APPEARANCE: &str = "org.freedesktop.appearance";
/// Long enough for most desktops to answer before anything is drawn in the wrong colours.
const PATIENCE: Duration = Duration::from_millis(150);

static TOLD: Mutex<Preferences> =
    Mutex::new(Preferences { dark: None, less_motion: false, more_contrast: false, double_click: None });

pub fn preferences() -> Preferences {
    *TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn listen(proxy: EventLoopProxy<Wake>) {
    let (first, answered) = channel();
    thread::spawn(move || follow(&proxy, &first).ok());
    wait(&answered);
}

fn wait(answered: &Receiver<()>) {
    answered.recv_timeout(PATIENCE).ok();
}

/// Asks the desktop's file manager to show a file, picked out in its folder.
pub fn pick_out(path: &Path) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let name = "org.freedesktop.FileManager1";
    let manager = Proxy::new(&connection, name, "/org/freedesktop/FileManager1", name)?;
    manager.call::<_, _, ()>("ShowItems", &(vec![address_of(path)], ""))
}

fn number(value: &Value) -> Option<u32> {
    match value {
        Value::Value(inner) => number(inner),
        Value::U32(number) => Some(*number),
        _ => None,
    }
}

fn read(portal: &Proxy) -> Preferences {
    let ask = |name: &str| {
        // Portals from before 2023 only have the first.
        let answer = ["Read", "ReadOne"]
            .iter()
            .rev()
            .find_map(|method| portal.call::<_, _, OwnedValue>(*method, &(APPEARANCE, name)).ok());
        answer.and_then(|value| number(&value))
    };
    Preferences {
        dark: ask("color-scheme").and_then(|scheme| match scheme {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }),
        less_motion: ask("reduced-motion") == Some(1),
        more_contrast: ask("contrast") == Some(1),
        double_click: None,
    }
}

fn follow(proxy: &EventLoopProxy<Wake>, first: &Sender<()>) -> zbus::Result<()> {
    let session = Connection::session()?;
    let path = "/org/freedesktop/portal/desktop";
    let portal = Proxy::new(&session, "org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Settings")?;
    let mut changes = portal.receive_signal("SettingChanged")?;
    loop {
        *TOLD.lock().unwrap_or_else(PoisonError::into_inner) = read(&portal);
        first.send(()).ok();
        if proxy.send_event(Wake::Preferences).is_err() || changes.next().is_none() {
            return Ok(());
        }
    }
}
