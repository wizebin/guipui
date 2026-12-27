use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process;
use std::time::SystemTime;

use crate::document::{Changes, Snapshot};
use crate::source::Source;
use crate::store::{hashed, named_for};

/// Up to this size a changed copy takes the place of the file. Larger ones are changed where they are, from a journal
/// that can finish the job after a crash, as a copy could take minutes and all the room on the disk.
const LARGEST_COPIED: u64 = 256 << 20;
const PART: usize = 4 << 20;
const JOURNAL: &[u8; 16] = b"byte explorer j1";

/// Tells whether a file is still as it was when it was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn of(metadata: &Metadata) -> Stamp {
        Stamp { length: metadata.len(), modified: metadata.modified().ok() }
    }
}

#[derive(Clone)]
pub struct Opened {
    pub path: PathBuf,
    pub source: Source,
    pub stamp: Stamp,
}

fn wrong(words: &str) -> io::Error {
    io::Error::other(words)
}

/// Opens a file for reading, first finishing any save of it that was cut short.
pub fn open(path: &Path, journals: Option<&Path>) -> io::Result<Opened> {
    let path = path.canonicalize()?;
    if !path.metadata()?.is_file() {
        return Err(wrong("It isn't a file."));
    }
    if let Some(journals) = journals {
        recover(&path, journals)?;
    }
    let file = File::open(&path)?;
    let stamp = Stamp::of(&file.metadata()?);
    Ok(Opened { path, source: Source::disk(file)?, stamp })
}

pub fn save(opened: &Path, stamp: Stamp, snapshot: &Snapshot, journals: Option<&Path>) -> io::Result<()> {
    save_with(opened, stamp, snapshot, journals, LARGEST_COPIED)
}

fn save_with(
    path: &Path,
    stamp: Stamp,
    snapshot: &Snapshot,
    journals: Option<&Path>,
    largest_copied: u64,
) -> io::Result<()> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    if Stamp::of(&file.metadata()?) != stamp {
        return Err(wrong("Another program has changed this file since it was opened. Use Save as to keep both."));
    }
    match journals {
        Some(journals) if snapshot.length() > largest_copied => in_place(&file, path, &snapshot.changes, journals),
        _ => match (replace(path, path, snapshot, true), journals) {
            (Err(problem), Some(journals)) if problem.kind() == io::ErrorKind::PermissionDenied => {
                in_place(&file, path, &snapshot.changes, journals)
            }
            (done, _) => done,
        },
    }
}

pub fn save_as(target: &Path, from: Option<(&Path, Stamp)>, snapshot: &Snapshot) -> io::Result<()> {
    let target = target.canonicalize().unwrap_or_else(|_| target.to_owned());
    let same =
        |(path, stamp): &(&Path, Stamp)| path.metadata().is_ok_and(|now| Stamp::of(&now) == *stamp && writable(&now));
    match from.filter(same) {
        Some((path, _)) => replace(path, &target, snapshot, true),
        None => replace(&target, &target, snapshot, false),
    }
}

#[cfg(unix)]
fn writable(metadata: &Metadata) -> bool {
    metadata.permissions().mode() & 0o200 != 0
}

#[cfg(not(unix))]
fn writable(metadata: &Metadata) -> bool {
    !metadata.permissions().readonly()
}

/// Makes the whole file beside `target` and then puts it there in one step. `copies` starts from a copy that the system
/// makes, which on many disks takes no time or room and keeps what else is known about the file.
fn replace(original: &Path, target: &Path, snapshot: &Snapshot, copies: bool) -> io::Result<()> {
    let name = target.file_name().ok_or_else(|| wrong("That isn't the name of a file."))?;
    let made = target.with_file_name(format!(".{}.{}.saving", name.to_string_lossy(), process::id()));
    let done = (|| {
        let mut file = if copies {
            fs::copy(original, &made)?;
            OpenOptions::new().write(true).open(&made)?
        } else {
            OpenOptions::new().write(true).create_new(true).open(&made)?
        };
        if copies {
            write_changes(&mut file, &snapshot.changes)?;
        } else {
            write_all(&mut file, snapshot)?;
        }
        if file.metadata()?.len() != snapshot.length() {
            return Err(wrong("The file changed while it was being saved."));
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&made, target)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&made);
        return done;
    }
    settle_folder(target);
    done
}

/// A name in a folder is only sure to last once the folder is written too. Not every system can.
fn settle_folder(path: &Path) {
    if let Some(folder) = path.parent().and_then(|folder| File::open(folder).ok()) {
        let _ = folder.sync_all();
    }
}

fn write_all(file: &mut File, snapshot: &Snapshot) -> io::Result<()> {
    let mut room = vec![0; PART];
    let mut at = 0;
    while at < snapshot.length() {
        let count = snapshot.read(at, &mut room)?;
        if count == 0 {
            return Err(wrong("The file got shorter while it was being saved."));
        }
        file.write_all(&room[..count])?;
        at += count as u64;
    }
    Ok(())
}

fn write_changes(file: &mut File, changes: &Changes) -> io::Result<()> {
    for (start, bytes) in runs(changes) {
        file.seek(SeekFrom::Start(start))?;
        file.write_all(&bytes)?;
    }
    Ok(())
}

fn runs(changes: &Changes) -> Vec<(u64, Vec<u8>)> {
    let mut runs: Vec<(u64, Vec<u8>)> = Vec::new();
    for (at, byte) in changes {
        match runs.last_mut() {
            Some((start, bytes)) if *start + bytes.len() as u64 == *at => bytes.push(*byte),
            _ => runs.push((*at, vec![*byte])),
        }
    }
    runs
}

struct Run {
    start: u64,
    before: Vec<u8>,
    after: Vec<u8>,
}

fn journal_for(path: &Path, journals: &Path) -> PathBuf {
    journals.join(named_for(path, "journal"))
}

fn in_place(mut file: &File, path: &Path, changes: &Changes, journals: &Path) -> io::Result<()> {
    let length = file.metadata()?.len();
    let mut parts = Vec::new();
    for (start, after) in runs(changes) {
        let mut before = vec![0; after.len()];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut before)?;
        parts.push(Run { start, before, after });
    }
    fs::create_dir_all(journals)?;
    let place = journal_for(path, journals);
    let mut journal = OpenOptions::new().write(true).create(true).truncate(false).open(&place)?;
    journal.try_lock().map_err(|_| wrong("Another window is saving this file."))?;
    journal.set_len(0)?;
    journal.write_all(&journal_bytes(path, length, &parts))?;
    journal.sync_all()?;
    settle_folder(&place);
    if let Err(problem) = write_runs(file, &parts, |run| &run.after) {
        return match write_runs(file, &parts, |run| &run.before) {
            Ok(()) => fs::remove_file(&place).and(Err(problem)),
            Err(_) => Err(wrong("Saving stopped partway. Open the file again to finish it.")),
        };
    }
    fs::remove_file(&place)
}

fn write_runs(mut file: &File, runs: &[Run], bytes: impl Fn(&Run) -> &Vec<u8>) -> io::Result<()> {
    for run in runs {
        file.seek(SeekFrom::Start(run.start))?;
        file.write_all(bytes(run))?;
    }
    file.sync_all()
}

fn journal_bytes(path: &Path, length: u64, runs: &[Run]) -> Vec<u8> {
    let name = path.as_os_str().as_encoded_bytes();
    let mut bytes = JOURNAL.to_vec();
    for number in [name.len() as u64, length, runs.len() as u64] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(name);
    for run in runs {
        bytes.extend(run.start.to_le_bytes());
        bytes.extend((run.after.len() as u64).to_le_bytes());
        bytes.extend(&run.before);
        bytes.extend(&run.after);
    }
    let check = hashed(&bytes);
    bytes.extend(check.to_le_bytes());
    bytes
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, count: u64) -> Option<Vec<u8>> {
        let (taken, rest) = self.0.split_at_checked(usize::try_from(count).ok()?)?;
        self.0 = rest;
        Some(taken.to_vec())
    }

    fn number(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
}

/// None unless it was written to the end, in which case the file itself hasn't been touched.
fn read_journal(bytes: &[u8], path: &Path) -> Option<(u64, Vec<Run>)> {
    let (body, check) = bytes.split_last_chunk::<8>()?;
    let ours = hashed(body) == u64::from_le_bytes(*check);
    let mut reader = Reader(body.strip_prefix(JOURNAL).filter(|_| ours)?);
    let (name, length, count) = (reader.number()?, reader.number()?, reader.number()?);
    if reader.take(name)? != path.as_os_str().as_encoded_bytes() {
        return None;
    }
    let mut runs = Vec::new();
    for _ in 0..count {
        let (start, size) = (reader.number()?, reader.number()?);
        runs.push(Run { start, before: reader.take(size)?, after: reader.take(size)? });
    }
    Some((length, runs))
}

fn recover(path: &Path, journals: &Path) -> io::Result<()> {
    let place = journal_for(path, journals);
    let Ok(mut journal) = OpenOptions::new().read(true).write(true).open(&place) else {
        return Ok(());
    };
    if journal.try_lock().is_err() {
        return Err(wrong("Another window is saving this file. Try again in a moment."));
    }
    let mut bytes = Vec::new();
    journal.read_to_end(&mut bytes)?;
    if let Some((length, runs)) = read_journal(&bytes, path) {
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        let mut expected = file.metadata()?.len() == length;
        for run in &runs {
            let mut now = vec![0; run.after.len()];
            file.seek(SeekFrom::Start(run.start))?;
            expected = expected && file.read_exact(&mut now).is_ok();
            let known = run.before.iter().zip(&run.after);
            expected = expected && now.iter().zip(known).all(|(now, (before, after))| now == before || now == after);
        }
        if expected {
            write_runs(&file, &runs, |run| &run.after)?;
        }
    }
    fs::remove_file(&place)
}

#[cfg(test)]
mod tests;
