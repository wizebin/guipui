//! What the interface needs of the system: a clipboard, `Preferences`, and the pointer's `Cursor`.

use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(target_arch = "wasm32")]
use std::sync::OnceLock;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Whether shortcuts hold Command rather than Control. In a browser it's the computer that says, not the build.
#[cfg(not(target_arch = "wasm32"))]
pub fn is_apple() -> bool {
    cfg!(any(target_os = "macos", target_os = "ios"))
}

#[cfg(target_arch = "wasm32")]
pub fn is_apple() -> bool {
    static APPLE: OnceLock<bool> = OnceLock::new();
    *APPLE.get_or_init(|| {
        let platform = web_sys::window().and_then(|window| window.navigator().platform().ok()).unwrap_or_default();
        ["Mac", "iPhone", "iPad"].iter().any(|apple| platform.starts_with(apple))
    })
}

/// What a person has asked of every application, in their system's settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// None where the system doesn't say.
    pub dark: Option<bool>,
    pub less_motion: bool,
    pub more_contrast: bool,
    /// The longest between the presses of a double click.
    pub double_click: Option<Duration>,
}

/// What a phone's keyboard has on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keyboard {
    #[default]
    Words,
    /// Digits and nothing else, not even a minus.
    Number,
    /// Digits and what's between the whole and the rest.
    Decimal,
    Phone,
    Email,
    /// For the address of a page.
    Web,
}

/// The system's clipboard, or something standing in for it.
pub trait Platform: Send + Sync {
    fn read_clipboard(&mut self) -> Option<String> {
        None
    }

    /// Asks for what's copied where reading it takes a while. True when the answer will come as a paste of its own.
    fn ask_to_paste(&mut self) -> bool {
        false
    }

    fn write_clipboard(&mut self, _text: &str) {}

    /// The files copied in a file manager. Look here before the text, which can be their names.
    fn read_files(&mut self) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Copies files, to be pasted in a file manager. False where that can't be done, as in a browser.
    fn write_files(&mut self, _files: &[PathBuf]) -> bool {
        false
    }

    fn read_kind(&mut self, _kind: &str) -> Option<Vec<u8>> {
        None
    }

    fn write_kinds(&mut self, text: &str, _kinds: &[(&str, &[u8])]) {
        self.write_clipboard(text);
    }
}

/// No clipboard at all.
pub struct NoPlatform;

impl Platform for NoPlatform {}

#[derive(Default)]
struct Held {
    text: Option<String>,
    files: Vec<PathBuf>,
    kinds: HashMap<String, Vec<u8>>,
}

/// A clipboard for tests. Copies of it hold the same things.
#[derive(Clone, Default)]
pub struct MemoryClipboard(Arc<Mutex<Held>>);

impl MemoryClipboard {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn contents(&self) -> Option<String> {
        self.held().text.clone()
    }
}

impl Platform for MemoryClipboard {
    fn read_clipboard(&mut self) -> Option<String> {
        self.contents()
    }

    fn write_clipboard(&mut self, text: &str) {
        self.write_kinds(text, &[]);
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        self.held().files.clone()
    }

    fn write_files(&mut self, files: &[PathBuf]) -> bool {
        let names: Vec<String> = files.iter().map(|path| path.display().to_string()).collect();
        *self.held() = Held { text: Some(names.join("\n")), files: files.to_vec(), kinds: HashMap::new() };
        true
    }

    fn read_kind(&mut self, kind: &str) -> Option<Vec<u8>> {
        self.held().kinds.get(kind).cloned()
    }

    fn write_kinds(&mut self, text: &str, kinds: &[(&str, &[u8])]) {
        let kinds = kinds.iter().map(|(kind, bytes)| ((*kind).to_owned(), bytes.to_vec())).collect();
        *self.held() = Held { text: Some(text.to_owned()), files: Vec::new(), kinds };
    }
}

/// What the mouse's pointer looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    ResizeColumn,
    ResizeRow,
    NotAllowed,
    Crosshair,
    Move,
    ResizeHorizontal,
    ResizeVertical,
    ResizeRising,
    ResizeFalling,
    ZoomIn,
    ZoomOut,
    Wait,
    Help,
}
