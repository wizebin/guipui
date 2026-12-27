use std::ffi::{OsStr, c_int, c_void};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use crate::listing::{Entry, EntryKind};

const BUFFER: usize = 256 * 1024;

const ATTR_CMN_ERROR: u32 = 0x2000_0000;
const SF_DATALESS: u32 = 0x4000_0000;
const DIR_MNTSTATUS_TRIGGER: u32 = 0x2;

const IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES: c_int = 3;
const IOPOL_SCOPE_THREAD: c_int = 1;
const IOPOL_MATERIALIZE_DATALESS_FILES_OFF: c_int = 1;

const FOLDER: u32 = 2;
const SYMLINK: u32 = 5;

unsafe extern "C" {
    fn setiopolicy_np(kind: c_int, scope: c_int, policy: c_int) -> c_int;
}

pub struct Lister {
    buffer: Vec<u64>,
}

impl Default for Lister {
    /// Also keeps this thread from making the system download anything that's only in iCloud.
    fn default() -> Lister {
        // SAFETY: takes three integers and changes only how this thread reads files.
        unsafe {
            setiopolicy_np(
                IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES,
                IOPOL_SCOPE_THREAD,
                IOPOL_MATERIALIZE_DATALESS_FILES_OFF,
            );
        }
        Lister { buffer: vec![0; BUFFER / size_of::<u64>()] }
    }
}

struct Record<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Record<'a> {
    fn take<const LENGTH: usize>(&mut self) -> Option<[u8; LENGTH]> {
        let taken = self.bytes.get(self.at..self.at + LENGTH)?;
        self.at += LENGTH;
        taken.try_into().ok()
    }

    fn word(&mut self) -> Option<u32> {
        self.take().map(u32::from_ne_bytes)
    }

    fn long(&mut self) -> Option<u64> {
        self.take().map(u64::from_ne_bytes)
    }

    fn word_if(&mut self, given: bool) -> Option<u32> {
        if given { self.word() } else { Some(0) }
    }

    fn long_if(&mut self, given: bool) -> Option<u64> {
        if given { self.long() } else { Some(0) }
    }

    fn name(&mut self) -> Option<&'a OsStr> {
        let start = self.at;
        let offset = self.word()? as i32;
        let length = self.word()? as usize;
        let from = start.checked_add_signed(offset as isize)?;
        let name = self.bytes.get(from..from.checked_add(length)?)?;
        Some(OsStr::from_bytes(name.strip_suffix(&[0]).unwrap_or(name)))
    }

    fn entry(&mut self) -> Option<Entry<'a>> {
        self.word()?;
        let common = self.word()?;
        let _volume = self.word()?;
        let folder = self.word()?;
        let file = self.word()?;
        let _fork = self.word()?;
        let failed = self.word_if(common & ATTR_CMN_ERROR != 0)? != 0;
        let name = self.name()?;
        if failed {
            return None;
        }
        let device = self.word_if(common & libc::ATTR_CMN_DEVID != 0)?;
        let kind = self.word_if(common & libc::ATTR_CMN_OBJTYPE != 0)?;
        let dated = common & libc::ATTR_CMN_MODTIME != 0;
        let changed = self.long_if(dated)? as i64;
        self.long_if(dated)?;
        let flags = self.word_if(common & libc::ATTR_CMN_FLAGS != 0)?;
        let number = self.long_if(common & libc::ATTR_CMN_FILEID != 0)?;
        let mount = self.word_if(folder & libc::ATTR_DIR_MOUNTSTATUS != 0)?;
        let links = self.word_if(file & libc::ATTR_FILE_LINKCOUNT != 0)?;
        let disk = self.long_if(file & libc::ATTR_FILE_ALLOCSIZE != 0)?;
        let apparent = self.long_if(file & libc::ATTR_FILE_DATALENGTH != 0)?;
        Some(Entry {
            name,
            kind: match kind {
                FOLDER => EntryKind::Folder,
                SYMLINK => EntryKind::Symlink,
                _ => EntryKind::File,
            },
            disk,
            apparent,
            changed,
            device: u64::from(device),
            file: number,
            shared: links > 1,
            mount: mount & (libc::DIR_MNTSTATUS_MNTPOINT | DIR_MNTSTATUS_TRIGGER) != 0,
            online: flags & SF_DATALESS != 0,
        })
    }
}

impl Lister {
    pub fn list(&mut self, folder: &Path, each: &mut dyn FnMut(Entry)) -> io::Result<()> {
        let flags = libc::O_DIRECTORY | libc::O_NONBLOCK;
        let folder = File::options().read(true).custom_flags(flags).open(folder)?;
        let mut wanted = libc::attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: libc::ATTR_CMN_RETURNED_ATTRS
                | ATTR_CMN_ERROR
                | libc::ATTR_CMN_NAME
                | libc::ATTR_CMN_DEVID
                | libc::ATTR_CMN_OBJTYPE
                | libc::ATTR_CMN_MODTIME
                | libc::ATTR_CMN_FLAGS
                | libc::ATTR_CMN_FILEID,
            volattr: 0,
            dirattr: libc::ATTR_DIR_MOUNTSTATUS,
            fileattr: libc::ATTR_FILE_LINKCOUNT | libc::ATTR_FILE_ALLOCSIZE | libc::ATTR_FILE_DATALENGTH,
            forkattr: 0,
        };
        loop {
            // SAFETY: the pointers are to a live attribute list and a live buffer of the length given.
            let found = unsafe {
                libc::getattrlistbulk(
                    folder.as_raw_fd(),
                    (&raw mut wanted).cast::<c_void>(),
                    self.buffer.as_mut_ptr().cast::<c_void>(),
                    BUFFER,
                    0,
                )
            };
            if found == 0 {
                return Ok(());
            }
            if found < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            // SAFETY: the same buffer, whose every byte was set when it was made.
            let bytes = unsafe { std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), BUFFER) };
            let mut at = 0;
            for _ in 0..found {
                let Some(length) = (Record { bytes, at }).word().filter(|length| *length > 0) else { break };
                let Some(record) = bytes.get(at..at + length as usize) else { break };
                if let Some(entry) = (Record { bytes: record, at: 0 }).entry() {
                    each(entry);
                }
                at += length as usize;
            }
        }
    }
}
