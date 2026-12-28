//! The system's clipboard.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use arboard::Clipboard;
use guipui::platform::Platform;

#[cfg(any(target_os = "macos", windows))]
use crate::kinds::{read_kind, write_kinds};

static PROVIDED: Mutex<Option<Box<dyn Platform>>> = Mutex::new(None);

/// On X11 what's copied is there only for as long as this is.
static KEPT: Mutex<Option<Clipboard>> = Mutex::new(None);

fn lock<Value>(shared: &'static Mutex<Value>) -> MutexGuard<'static, Value> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn provide_clipboard(clipboard: Option<Box<dyn Platform>>) {
    *lock(&PROVIDED) = clipboard;
}

/// Hands what was copied to the system's clipboard manager, if it has one. Call it before leaving.
pub fn leave_clipboard() {
    provide_clipboard(None);
    lock(&KEPT).take();
}

fn ask<Answer>(question: impl FnOnce(&mut Clipboard) -> Result<Answer, arboard::Error>) -> Option<Answer> {
    let mut kept = lock(&KEPT);
    if kept.is_none() {
        *kept = Clipboard::new().ok();
    }
    question(kept.as_mut()?).ok()
}

/// The same clipboard the interface uses, for an application to read and write itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClipboard;

impl Platform for SystemClipboard {
    fn read_clipboard(&mut self) -> Option<String> {
        match lock(&PROVIDED).as_mut() {
            Some(provided) => provided.read_clipboard(),
            None => ask(Clipboard::get_text),
        }
    }

    fn write_clipboard(&mut self, text: &str) {
        match lock(&PROVIDED).as_mut() {
            Some(provided) => provided.write_clipboard(text),
            None => {
                ask(|clipboard| clipboard.set_text(text));
            }
        }
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        match lock(&PROVIDED).as_mut() {
            Some(provided) => provided.read_files(),
            None => ask(|clipboard| clipboard.get().file_list()).unwrap_or_default(),
        }
    }

    fn write_files(&mut self, files: &[PathBuf]) -> bool {
        match lock(&PROVIDED).as_mut() {
            Some(provided) => provided.write_files(files),
            None => ask(|clipboard| clipboard.set().file_list(files)).is_some(),
        }
    }

    fn read_kind(&mut self, kind: &str) -> Option<Vec<u8>> {
        match lock(&PROVIDED).as_mut() {
            Some(provided) => provided.read_kind(kind),
            #[cfg(any(target_os = "macos", windows))]
            None => read_kind(kind),
            #[cfg(not(any(target_os = "macos", windows)))]
            None => None,
        }
    }

    fn write_kinds(&mut self, text: &str, kinds: &[(&str, &[u8])]) {
        if let Some(provided) = lock(&PROVIDED).as_mut() {
            return provided.write_kinds(text, kinds);
        }
        #[cfg(any(target_os = "macos", windows))]
        write_kinds(text, kinds);
        #[cfg(not(any(target_os = "macos", windows)))]
        self.write_clipboard(text);
    }
}
