//! Keeping words by name from one time to the next, in the same way on a desk, a phone and a web page.

use std::cell::RefCell;
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::io::{Error, ErrorKind, Result};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[cfg(target_arch = "wasm32")]
use web_sys::{Storage, window};

#[cfg(not(target_arch = "wasm32"))]
use crate::folder::own_folder;

enum Place {
    #[cfg(not(target_arch = "wasm32"))]
    Folder(PathBuf),
    /// Every application at the same address shares one, so each has its own word before its names.
    #[cfg(target_arch = "wasm32")]
    Page(Storage, String),
    Memory(RefCell<BTreeMap<String, String>>),
}

/// Files in the application's own folder, or on a web page what the browser keeps for it.
///
/// ```ignore
/// let store = Store::own("com.example.notes").unwrap_or_else(|_| Store::in_memory());
/// store.write("settings.json", &serde_json::to_string(&settings)?)?;
/// ```
///
/// A browser keeps about 5 MB for each address, and forgets it if it's told to. For more than that, or for what isn't
/// words, on a desk and a phone there's [`own_folder`].
pub struct Store(Place);

/// Parts with `/` between them, none of which leads out of the folder they're all in.
pub(crate) fn check(name: &str) -> Result<()> {
    let good = |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', ':', '\0']);
    if name.split('/').all(good) {
        return Ok(());
    }
    Err(Error::new(
        ErrorKind::InvalidInput,
        format!("{name:?} can't be a name here: use parts with / between them, none of which begins with a dot"),
    ))
}

#[cfg(target_arch = "wasm32")]
fn refused(said: &str) -> Error {
    Error::other(format!("the browser {said}"))
}

impl Store {
    /// The one of this name, as `com.example.notes`. It fails where the system or the browser keeps nothing.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn own(name: &str) -> Result<Store> {
        Ok(Store::at(own_folder(name)?))
    }

    /// The one of this name, as `com.example.notes`. It fails where the system or the browser keeps nothing.
    #[cfg(target_arch = "wasm32")]
    pub fn own(name: &str) -> Result<Store> {
        let storage = window().and_then(|window| window.local_storage().ok().flatten());
        Ok(Store(Place::Page(storage.ok_or_else(|| refused("keeps nothing for this page"))?, name.to_owned())))
    }

    /// In a folder of your own choosing.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn at(folder: impl Into<PathBuf>) -> Store {
        Store(Place::Folder(folder.into()))
    }

    /// Gone once it's dropped, for a test or for where nothing can be kept.
    pub fn in_memory() -> Store {
        Store(Place::Memory(RefCell::default()))
    }

    /// None if there's nothing of that name. An error isn't the same: what's there couldn't be read, so think before
    /// writing over it.
    pub fn read(&self, name: &str) -> Result<Option<String>> {
        check(name)?;
        match &self.0 {
            #[cfg(not(target_arch = "wasm32"))]
            Place::Folder(folder) => match fs::read_to_string(folder.join(name)) {
                Err(why) if why.kind() == ErrorKind::NotFound => Ok(None),
                read => read.map(Some),
            },
            #[cfg(target_arch = "wasm32")]
            Place::Page(storage, own) => {
                storage.get_item(&format!("{own}/{name}")).map_err(|_| refused("wouldn't give what it kept"))
            }
            Place::Memory(kept) => Ok(kept.borrow().get(name).cloned()),
        }
    }

    /// All of it or none: if it's stopped halfway, what was there before is still whole.
    pub fn write(&self, name: &str, kept: &str) -> Result<()> {
        check(name)?;
        match &self.0 {
            #[cfg(not(target_arch = "wasm32"))]
            Place::Folder(folder) => {
                let place = folder.join(name);
                if let Some(within) = place.parent() {
                    fs::create_dir_all(within)?;
                }
                let mut beside = place.clone().into_os_string();
                beside.push(".new");
                fs::write(&beside, kept)?;
                fs::rename(beside, place)
            }
            #[cfg(target_arch = "wasm32")]
            Place::Page(storage, own) => {
                storage.set_item(&format!("{own}/{name}"), kept).map_err(|_| refused("has no room for more"))
            }
            Place::Memory(all) => {
                all.borrow_mut().insert(name.to_owned(), kept.to_owned());
                Ok(())
            }
        }
    }

    /// It's no error if there was nothing.
    pub fn remove(&self, name: &str) -> Result<()> {
        check(name)?;
        match &self.0 {
            #[cfg(not(target_arch = "wasm32"))]
            Place::Folder(folder) => match fs::remove_file(folder.join(name)) {
                Err(why) if why.kind() != ErrorKind::NotFound => Err(why),
                _ => Ok(()),
            },
            #[cfg(target_arch = "wasm32")]
            Place::Page(storage, own) => {
                storage.remove_item(&format!("{own}/{name}")).map_err(|_| refused("wouldn't let go of it"))
            }
            Place::Memory(kept) => {
                kept.borrow_mut().remove(name);
                Ok(())
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::{env, fs, process};

    use super::Store;

    #[test]
    fn whats_written_is_read_again_until_its_removed() {
        let folder = env::temp_dir().join(format!("guipui-store-{}", process::id()));
        for store in [Store::at(&folder), Store::in_memory()] {
            assert_eq!(store.read("books/one/book.json").unwrap(), None);
            store.write("books/one/book.json", "first").unwrap();
            store.write("books/one/book.json", "second").unwrap();
            assert_eq!(store.read("books/one/book.json").unwrap().as_deref(), Some("second"));
            store.remove("books/one/book.json").unwrap();
            store.remove("books/one/book.json").unwrap();
            assert_eq!(store.read("books/one/book.json").unwrap(), None);
        }
        assert_eq!(fs::read_dir(folder.join("books/one")).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_cant_be_read_isnt_taken_for_nothing() {
        let folder = env::temp_dir().join(format!("guipui-store-broken-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("broken"), [0xff, 0xfe]).unwrap();
        assert!(Store::at(&folder).read("broken").is_err());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn no_name_leads_out_of_it() {
        let store = Store::in_memory();
        for name in ["", "../else", "a/../../b", "/etc/hosts", "a//b", ".hidden", "a\\b", "c:thing"] {
            assert!(store.write(name, "").is_err(), "{name}");
        }
    }
}
