//! Where an application keeps what it has to remember.

#[cfg(not(target_os = "android"))]
use std::env;
use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::PathBuf;

#[cfg(target_os = "android")]
use crate::phone::android::kept_in;

#[cfg(not(target_os = "android"))]
fn kept_in() -> Option<PathBuf> {
    let from = |name: &str| env::var_os(name).filter(|place| !place.is_empty()).map(PathBuf::from);
    let chosen = from("GUIPUI_HOME");
    if chosen.is_some() {
        return chosen;
    }
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        from("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(windows) {
        from("APPDATA")
    } else {
        from("XDG_DATA_HOME").or_else(|| from("HOME").map(|home| home.join(".local/share")))
    }
}

/// The folder of this name for the application's own files, made if it isn't there yet. On a phone it's within the
/// application, and goes with it. On a desk it's where the system has everyone's, so give it a name nothing else would have.
///
/// ```ignore
/// let notes = own_folder("com.example.notes")?.join("notes.json");
/// ```
///
/// Give it to what's made rather than ask for it there, and a test can give another. To try an application without touching
/// what's really kept, start it with `GUIPUI_HOME` as another folder.
pub fn own_folder(name: &str) -> Result<PathBuf> {
    let place =
        kept_in().ok_or_else(|| Error::new(ErrorKind::NotFound, "the system doesn't say where files are kept"))?;
    let folder = place.join(name);
    fs::create_dir_all(&folder)?;
    Ok(folder)
}
