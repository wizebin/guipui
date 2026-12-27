use std::ffi::{OsString, c_void};
use std::fs::File;
use std::io;
use std::mem::offset_of;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FileIdBothDirectoryInfo, GetFileInformationByHandleEx,
};

use crate::listing::{Entry, EntryKind};

const BUFFER: usize = 256 * 1024;
const MOUNT_POINT: u32 = 0xa000_0003;
const NAME_SURROGATE: u32 = 0x2000_0000;
const TICKS_A_SECOND: i64 = 10_000_000;
const SECONDS_1601_TO_1970: i64 = 11_644_473_600;

pub struct Lister {
    buffer: Vec<u64>,
}

impl Default for Lister {
    fn default() -> Lister {
        Lister { buffer: vec![0; BUFFER / size_of::<u64>()] }
    }
}

impl Lister {
    pub fn list(&mut self, folder: &Path, each: &mut dyn FnMut(Entry)) -> io::Result<()> {
        let folder = File::options()
            .access_mode(FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(folder)?;
        loop {
            // SAFETY: the handle is open and the buffer is live and of the length given.
            let found = unsafe {
                GetFileInformationByHandleEx(
                    folder.as_raw_handle(),
                    FileIdBothDirectoryInfo,
                    self.buffer.as_mut_ptr().cast::<c_void>(),
                    BUFFER as u32,
                )
            };
            if found == 0 {
                let error = io::Error::last_os_error();
                let done = error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32);
                return if done { Ok(()) } else { Err(error) };
            }
            self.each_record(each);
        }
    }

    fn each_record(&self, each: &mut dyn FnMut(Entry)) {
        let start = self.buffer.as_ptr().cast::<u8>();
        let mut at = 0;
        while at + size_of::<FILE_ID_BOTH_DIR_INFO>() <= BUFFER {
            // SAFETY: the system wrote a whole record here, aligned to 8 bytes, and the bounds were just checked.
            let record = unsafe { &*start.add(at).cast::<FILE_ID_BOTH_DIR_INFO>() };
            let name_at = at + offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
            let name_length = (record.FileNameLength as usize).min(BUFFER - name_at) / size_of::<u16>();
            // SAFETY: the name follows its record inside the buffer.
            let name = unsafe { std::slice::from_raw_parts(start.add(name_at).cast::<u16>(), name_length) };
            let name = OsString::from_wide(name);
            if name != "." && name != ".." {
                let attributes = record.FileAttributes;
                let tag = if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 { record.EaSize } else { 0 };
                let elsewhere = tag & NAME_SURROGATE != 0;
                let kind = match attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
                    true if tag == MOUNT_POINT || !elsewhere => EntryKind::Folder,
                    _ if elsewhere => EntryKind::Symlink,
                    _ => EntryKind::File,
                };
                each(Entry {
                    name: &name,
                    kind,
                    disk: record.AllocationSize.max(0) as u64,
                    apparent: record.EndOfFile.max(0) as u64,
                    changed: record.LastWriteTime / TICKS_A_SECOND - SECONDS_1601_TO_1970,
                    device: 0,
                    file: record.FileId as u64,
                    // A listing doesn't say how many names a file has, so they're all compared.
                    shared: kind == EntryKind::File && record.FileId != 0,
                    mount: tag == MOUNT_POINT,
                    online: attributes & FILE_ATTRIBUTE_RECALL_ON_OPEN != 0,
                });
            }
            if record.NextEntryOffset == 0 {
                return;
            }
            at += record.NextEntryOffset as usize;
        }
    }
}
