use clipboard_win::Clipboard;
use clipboard_win::options::NoClear;
use clipboard_win::raw::{empty, get_vec, register_format, set_string_with, set_without_clear};

/// Another application can have the clipboard open for a moment.
const ATTEMPTS: usize = 10;

pub fn read_kind(kind: &str) -> Option<Vec<u8>> {
    let format = register_format(kind)?.get();
    let _open = Clipboard::new_attempts(ATTEMPTS).ok()?;
    let mut bytes = Vec::new();
    get_vec(format, &mut bytes).ok()?;
    // Windows rounds sizes up, and some applications end text with a zero.
    while kind.ends_with("xml") && bytes.last() == Some(&0) {
        bytes.pop();
    }
    Some(bytes)
}

pub fn write_kinds(text: &str, kinds: &[(&str, &[u8])]) {
    let Ok(_open) = Clipboard::new_attempts(ATTEMPTS) else { return };
    if empty().is_err() {
        return;
    }
    set_string_with(text, NoClear).ok();
    for (kind, bytes) in kinds {
        if let Some(format) = register_format(kind) {
            set_without_clear(format.get(), bytes).ok();
        }
    }
}
