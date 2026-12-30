//! Files that go along with an application instead of inside it, for what's too large to have in memory all the time.
//!
//! They're in a folder named `shipped`, beside your `Cargo.toml` as you work on it. `cargo guipui` puts it in the page, or
//! in what a phone installs. For a computer, put it next to the program, or in the `Resources` of a Mac's bundle. All of it
//! can be seen by anyone who has the application.

#[cfg(target_os = "android")]
use std::{ffi::CString, io::Read};
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::{fs, path::Path};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_futures::spawn_local;

use crate::app::Handle;
#[cfg(target_os = "android")]
use crate::phone::android::activity;
use crate::store::check;
#[cfg(target_arch = "wasm32")]
use crate::web::fetched;

const FOLDER: &str = "shipped";

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn read(path: &str) -> Result<Vec<u8>, String> {
    check(path).map_err(|why| why.to_string())?;
    let program = std::env::current_exe().ok();
    let beside = program.as_deref().and_then(Path::parent).into_iter();
    let places = beside.flat_map(|folder| [folder.join(FOLDER), folder.join("../Resources").join(FOLDER)]);
    // Cargo says where that is to what it runs.
    let working = std::env::var_os("CARGO_MANIFEST_DIR").map(|folder| Path::new(&folder).join(FOLDER));
    let folder = places.chain(working).find(|folder| folder.is_dir()).ok_or("there's no `shipped` folder")?;
    fs::read(folder.join(path)).map_err(|why| format!("{path}: {why}"))
}

#[cfg(target_os = "android")]
pub(crate) fn read(path: &str) -> Result<Vec<u8>, String> {
    check(path).map_err(|why| why.to_string())?;
    let activity = activity().ok_or("nothing has started")?;
    let name = CString::new(format!("{FOLDER}/{path}")).map_err(|why| why.to_string())?;
    let mut file = activity.asset_manager().open(&name).ok_or_else(|| format!("{path}: there's no such file"))?;
    let mut held = Vec::new();
    file.read_to_end(&mut held).map_err(|why| format!("{path}: {why}"))?;
    Ok(held)
}

impl<M: Send + 'static> Handle<M> {
    /// Gets one of the files that are `shipped`, without holding up the window, and sends the message `then` makes of it.
    /// That's also the place to do more that's slow with it, as reading a model is: it's on a thread of its own, except in a
    /// browser, which has none.
    ///
    /// A path has `/` between its parts on every system, and can't lead out of the folder.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load(&self, path: &str, then: impl FnOnce(Result<Vec<u8>, String>) -> M + Send + 'static) {
        let path = path.to_owned();
        self.work(move || then(read(&path)));
    }

    #[cfg(target_arch = "wasm32")]
    pub fn load(&self, path: &str, then: impl FnOnce(Result<Vec<u8>, String>) -> M + Send + 'static) {
        let (handle, path) = (self.clone(), path.to_owned());
        spawn_local(async move {
            let got = match check(&path) {
                Ok(()) => fetched(&format!("{FOLDER}/{path}")).await.map_err(|why| format!("{path}: {why}")),
                Err(why) => Err(why.to_string()),
            };
            handle.send(then(got));
        });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::time::Duration;

    use crate::app::Handle;

    #[test]
    fn one_that_is_not_there_says_which() {
        let (handle, heard) = Handle::apart();
        handle.load("stone.glb", |got| got.map(|_| ()));
        let why = heard.recv_timeout(Duration::from_secs(5)).unwrap().unwrap_err();
        assert!(why.contains("stone.glb") || why.contains("shipped"), "{why}");
    }

    #[test]
    fn nothing_outside_the_folder_is_read() {
        let (handle, heard) = Handle::apart();
        for path in ["../Cargo.toml", "/etc/hosts", "stones/../../Cargo.toml", ""] {
            handle.load(path, |got| got.map(|_| ()));
            let why = heard.recv_timeout(Duration::from_secs(5)).unwrap().unwrap_err();
            assert!(why.contains("can't be a name here"), "{path}: {why}");
        }
    }
}
