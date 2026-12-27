use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

use guipui::file::File;

const LARGEST: u64 = 64 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    modified: Option<SystemTime>,
    length: u64,
}

#[derive(Clone, Debug)]
pub struct OpenFile {
    pub file: File,
    stamp: Option<Stamp>,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let facts = fs::metadata(path).ok()?;
    Some(Stamp { modified: facts.modified().ok(), length: facts.len() })
}

impl OpenFile {
    pub fn new(file: File) -> OpenFile {
        let stamp = file.path().and_then(stamp);
        OpenFile { file, stamp }
    }

    pub fn changed_elsewhere(&self) -> bool {
        let now = self.file.path().and_then(stamp);
        now.is_some() && now != self.stamp
    }
}

pub fn read(file: &File) -> Result<Vec<u8>, String> {
    if let Some(path) = file.path()
        && !fs::metadata(path).map_err(|problem| problem.to_string())?.is_file()
    {
        return Err("it isn't a file".to_owned());
    }
    if file.size().is_some_and(|size| size > LARGEST) {
        return Err("it's larger than 64 MB".to_owned());
    }
    file.read().map_err(|problem| problem.to_string())
}

/// Writes beside the file and then swaps, so a full disk or a crash can't leave half a drawing.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let explain = |problem: std::io::Error| problem.to_string();
    // Through a link, so that the link stays one.
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let folder = real.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let beside = folder.join(format!(".{}.{}.part", File::at(real.as_path()).name(), std::process::id()));
    let finish = || {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&beside)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        if let Ok(facts) = fs::metadata(&real) {
            if facts.permissions().readonly() {
                return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the file is read only"));
            }
            fs::set_permissions(&beside, facts.permissions())?;
        }
        fs::rename(&beside, &real)
    };
    let done = finish();
    if done.is_err() {
        fs::remove_file(&beside).ok();
    }
    done.map_err(explain)
}
