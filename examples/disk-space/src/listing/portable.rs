use std::fs::{read_dir, symlink_metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::listing::{Entry, EntryKind};

#[derive(Default)]
pub struct Lister {}

impl Lister {
    pub fn list(&mut self, folder: &Path, each: &mut dyn FnMut(Entry)) -> io::Result<()> {
        let own_device = symlink_metadata(folder)?.dev();
        for entry in read_dir(folder)? {
            let entry = entry?;
            let Ok(about) = entry.metadata() else { continue };
            let kind = match about.file_type() {
                kind if kind.is_dir() => EntryKind::Folder,
                kind if kind.is_symlink() => EntryKind::Symlink,
                _ => EntryKind::File,
            };
            each(Entry {
                name: &entry.file_name(),
                kind,
                disk: about.blocks() * 512,
                apparent: about.size(),
                changed: about.mtime(),
                device: about.dev(),
                file: about.ino(),
                shared: kind != EntryKind::Folder && about.nlink() > 1,
                mount: kind == EntryKind::Folder && about.dev() != own_device,
                online: false,
            });
        }
        Ok(())
    }
}
