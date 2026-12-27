use std::io;
use std::path::{Path, PathBuf};

use guipui_window::app::Handle;

use crate::app::Msg;
use crate::listing::pretend;

pub const MADE_UP: bool = true;

/// A page has no threads, so one after another.
pub fn at_once<Part, Done>(parts: impl IntoIterator<Item = Part>, work: impl Fn(Part) -> Done) -> Vec<Done> {
    parts.into_iter().map(work).collect()
}

pub fn folder_changed(folder: &Path) -> io::Result<i64> {
    pretend::folder_changed(folder)
}

pub fn choose_folder(_handle: &Handle<Msg>, _near: Option<PathBuf>) {}
