use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static MADE: AtomicU32 = AtomicU32::new(0);

/// A file being written in a folder of its own beside where it will end up. It takes its place only when it's kept, so
/// nothing half written is ever left under the name that was asked for. The folder also catches what encoders leave
/// lying about, which AVFoundation does.
pub struct Unfinished {
    folder: PathBuf,
    file: PathBuf,
    target: PathBuf,
}

impl Unfinished {
    pub fn new(target: &Path) -> io::Result<Unfinished> {
        let name = target.file_name().ok_or_else(|| io::Error::other("That isn't the name of a file."))?;
        let number = MADE.fetch_add(1, Ordering::Relaxed);
        let folder = target.with_file_name(format!(".unfinished-{}-{number}", std::process::id()));
        fs::create_dir(&folder)?;
        Ok(Unfinished { file: folder.join(name), folder, target: target.to_owned() })
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    pub fn keep(self) -> io::Result<()> {
        File::options().write(true).open(&self.file)?.sync_all()?;
        fs::rename(&self.file, &self.target)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok();
    }
}
