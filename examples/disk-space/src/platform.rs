use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use guipui_window::app::Handle;
use guipui_window::dialog::Dialog;

use crate::app::Msg;

/// Whether it's a page, which can't read a disk and shows one that was made up.
pub const MADE_UP: bool = false;

/// Does the work on each part at once, a thread to each.
pub fn at_once<Part: Send, Done: Send>(
    parts: impl IntoIterator<Item = Part>,
    work: impl Fn(Part) -> Done + Sync,
) -> Vec<Done> {
    let work = &work;
    std::thread::scope(|scope| {
        let workers: Vec<_> = parts.into_iter().map(|part| scope.spawn(move || work(part))).collect();
        workers.into_iter().filter_map(|worker| worker.join().ok()).collect()
    })
}

/// When a folder was last changed, in seconds since 1970.
pub fn folder_changed(folder: &Path) -> io::Result<i64> {
    let about = std::fs::metadata(folder)?;
    if !about.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let since = about.modified().ok().and_then(|when| when.duration_since(UNIX_EPOCH).ok());
    Ok(since.map_or(0, |since| since.as_secs() as i64))
}

pub fn choose_folder(handle: &Handle<Msg>, near: Option<PathBuf>) {
    // Without one there's no window to ask from.
    let Some(waker) = handle.waker() else { return };
    let dialog = Dialog::new().title("Choose a folder to look through");
    let dialog = near.into_iter().fold(dialog, Dialog::starts_in);
    let handle = handle.clone();
    dialog.open_folder(waker, move |folder| {
        if let Some(folder) = folder {
            handle.send(Msg::Open(folder));
        }
    });
}
