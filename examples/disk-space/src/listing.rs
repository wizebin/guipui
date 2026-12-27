#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(target_os = "linux", all(test, unix)))]
pub mod portable;
#[cfg(any(target_arch = "wasm32", test))]
pub mod pretend;
#[cfg(windows)]
pub mod windows;

use std::ffi::OsStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
    Symlink,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry<'a> {
    pub name: &'a OsStr,
    pub kind: EntryKind,
    pub disk: u64,
    pub apparent: u64,
    pub changed: i64,
    pub device: u64,
    pub file: u64,
    pub shared: bool,
    pub mount: bool,
    pub online: bool,
}
