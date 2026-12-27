use std::io;
use std::path::{Path, PathBuf};

use guipui::file::File;

use crate::document::Snapshot;
use crate::highlight::Highlight;
#[cfg(not(target_arch = "wasm32"))]
use crate::save::{self, Opened, Stamp};
use crate::source::Source;
#[cfg(not(target_arch = "wasm32"))]
use crate::store;

/// A file that's open, or bytes that were never in one.
#[derive(Clone)]
pub struct Loaded {
    pub name: String,
    pub path: Option<PathBuf>,
    pub source: Source,
    pub highlights: Vec<Highlight>,
    #[cfg(not(target_arch = "wasm32"))]
    stamp: Option<Stamp>,
}

impl Loaded {
    pub fn held(name: &str, bytes: Vec<u8>, highlights: Vec<Highlight>) -> Loaded {
        Loaded {
            name: name.to_owned(),
            path: None,
            source: Source::held(bytes),
            highlights,
            #[cfg(not(target_arch = "wasm32"))]
            stamp: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn on_disk(opened: Opened, config: Option<&Path>) -> Loaded {
        let name = opened.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let highlights = config.map(|config| store::load(config, &opened.path)).unwrap_or_default();
        Loaded { name, path: Some(opened.path), source: opened.source, highlights, stamp: Some(opened.stamp) }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn open(file: &File, _config: Option<&Path>) -> io::Result<Loaded> {
    Ok(Loaded::held(file.name(), file.read()?, Vec::new()))
}

#[cfg(target_arch = "wasm32")]
pub fn save(_opened: &Loaded, _snapshot: &Snapshot, _config: Option<&Path>) -> io::Result<Loaded> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(target_arch = "wasm32")]
pub fn keep(_config: &Path, _path: &Path, _highlights: &[Highlight]) -> io::Result<()> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open(file: &File, config: Option<&Path>) -> io::Result<Loaded> {
    match file.path() {
        Some(path) => {
            let journals = config.map(store::journals);
            Ok(Loaded::on_disk(save::open(path, journals.as_deref())?, config))
        }
        None => Ok(Loaded::held(file.name(), file.read()?, Vec::new())),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save(opened: &Loaded, snapshot: &Snapshot, config: Option<&Path>) -> io::Result<Loaded> {
    let (Some(path), Some(stamp)) = (&opened.path, opened.stamp) else {
        return Err(io::ErrorKind::NotFound.into());
    };
    let journals = config.map(store::journals);
    save::save(path, stamp, snapshot, journals.as_deref())?;
    Ok(Loaded::on_disk(save::open(path, journals.as_deref())?, config))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_as(
    target: &Path,
    opened: &Loaded,
    snapshot: &Snapshot,
    highlights: &[Highlight],
    config: Option<&Path>,
) -> io::Result<Loaded> {
    save::save_as(target, opened.path.as_deref().zip(opened.stamp), snapshot)?;
    let made = save::open(target, None)?;
    if let Some(config) = config {
        store::keep(config, &made.path, highlights)?;
    }
    Ok(Loaded::on_disk(made, config))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn keep(config: &Path, path: &Path, highlights: &[Highlight]) -> io::Result<()> {
    store::keep(config, path, highlights)
}
