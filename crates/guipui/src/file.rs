//! A `File` that was dropped, chosen or made.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, PartialEq)]
enum Kept {
    At(PathBuf),
    Held(Arc<[u8]>),
}

#[derive(Clone, PartialEq)]
pub struct File {
    name: Arc<str>,
    kept: Kept,
}

impl File {
    /// The file at a path. Nothing is read yet.
    pub fn at(path: impl Into<PathBuf>) -> File {
        let path = path.into();
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        File { name: name.into(), kept: Kept::At(path) }
    }

    /// One that's only in memory.
    pub fn held(name: impl Into<Arc<str>>, contents: impl Into<Arc<[u8]>>) -> File {
        File { name: name.into(), kept: Kept::Held(contents.into()) }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn extension(&self) -> Option<String> {
        Path::new(&*self.name).extension().map(|end| end.to_string_lossy().to_lowercase())
    }

    /// None for one that's only in memory, and in a browser.
    pub fn path(&self) -> Option<&Path> {
        match &self.kept {
            Kept::At(path) => Some(path),
            Kept::Held(_) => None,
        }
    }

    pub fn size(&self) -> Option<u64> {
        match &self.kept {
            Kept::At(path) => path.metadata().ok().filter(|about| about.is_file()).map(|about| about.len()),
            Kept::Held(contents) => Some(contents.len() as u64),
        }
    }

    pub fn read(&self) -> io::Result<Vec<u8>> {
        match &self.kept {
            Kept::At(path) => std::fs::read(path),
            Kept::Held(contents) => Ok(contents.to_vec()),
        }
    }
}

impl fmt::Debug for File {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kept {
            Kept::At(path) => write!(out, "File({})", path.display()),
            Kept::Held(contents) => write!(out, "File({}, {} bytes)", self.name, contents.len()),
        }
    }
}
