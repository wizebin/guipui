use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::listing::{Entry, EntryKind};
use crate::scan::now;

pub const DISK: &str = "/Made-up disk";

const SEED: u64 = 0x5eed_d15c;
const BLOCK: u64 = 4096;
const DAY: i64 = 86_400;
const KB: u64 = 1000;
const MB: u64 = 1000 * KB;
const GB: u64 = 1000 * MB;

/// Files of one kind in one folder. Those with more files than names are numbered.
struct Batch {
    folder: &'static str,
    count: usize,
    names: &'static [&'static str],
    ending: &'static str,
    bytes: (u64, u64),
    oldest: i64,
}

const fn batch(
    folder: &'static str,
    count: usize,
    names: &'static [&'static str],
    ending: &'static str,
    bytes: (u64, u64),
    oldest: i64,
) -> Batch {
    Batch { folder, count, names, ending, bytes, oldest }
}

const TRIPS: &[&str] = &["Beach day", "Mountain walk", "Night train", "Harbour at dusk", "First snow", "Garden party"];
const FILMS: &[&str] = &["The Paper Lighthouse", "Seven Umbrellas", "Slow River", "A Fox at Noon", "Moonmilk"];
const TRACKS: &[&str] = &["Opening", "Lanterns", "Undertow", "Glasshouse", "Halfway", "Copper", "Drift", "Afterglow"];
const PAPERS: &[&str] = &["Letter", "Invoice", "Lease", "Recipe", "Meeting notes", "Travel plan", "Warranty"];
const MODULES: &[&str] = &["index", "parser", "events", "layout", "router", "store", "tokens", "utils"];
const THINGS: &[&str] = &["harbour", "crane", "lantern", "rope", "gull", "crate", "sail", "buoy"];

const BATCHES: [Batch; 42] = [
    batch("Home/Movies/Holidays", 16, TRIPS, "mov", (600 * MB, 6 * GB), 1400),
    batch("Home/Movies/Films", 5, FILMS, "mkv", (3 * GB, 9 * GB), 900),
    batch("Home/Movies/Edits", 7, TRIPS, "mp4", (300 * MB, 3 * GB), 300),
    batch("Home/Movies/Edits/Cache", 90, &["render"], "tmp", (8 * MB, 70 * MB), 60),
    batch("Home/Pictures/Coast", 260, &["IMG"], "cr3", (21 * MB, 36 * MB), 1200),
    batch("Home/Pictures/Coast", 260, &["IMG"], "jpg", (3 * MB, 9 * MB), 1200),
    batch("Home/Pictures/Forest", 310, &["IMG"], "cr3", (21 * MB, 36 * MB), 700),
    batch("Home/Pictures/Forest", 140, &["IMG"], "jpg", (3 * MB, 9 * MB), 700),
    batch("Home/Pictures/City at night", 380, &["DSC"], "jpg", (4 * MB, 14 * MB), 200),
    batch("Home/Pictures/Screenshots", 130, &["Screenshot"], "png", (180 * KB, 5 * MB), 500),
    batch("Home/Pictures/Posters", 9, THINGS, "psd", (120 * MB, 900 * MB), 400),
    batch("Home/Music/Quiet Machines", 12, TRACKS, "flac", (18 * MB, 60 * MB), 1500),
    batch("Home/Music/Tin Orchard", 11, TRACKS, "flac", (18 * MB, 60 * MB), 1100),
    batch("Home/Music/Salt and Static", 14, TRACKS, "flac", (18 * MB, 60 * MB), 800),
    batch("Home/Music/Mixtapes", 85, TRACKS, "mp3", (4 * MB, 14 * MB), 2600),
    batch("Home/Music/Recordings", 22, &["Take"], "wav", (40 * MB, 420 * MB), 250),
    batch("Home/Documents/Letters", 60, PAPERS, "docx", (20 * KB, 900 * KB), 2000),
    batch("Home/Documents/Scans", 75, PAPERS, "pdf", (300 * KB, 24 * MB), 1800),
    batch("Home/Documents/Accounts", 24, &["Budget"], "xlsx", (30 * KB, 2 * MB), 900),
    batch("Home/Documents/Books", 18, FILMS, "epub", (700 * KB, 30 * MB), 1600),
    batch("Home/Downloads", 9, &["Installer"], "dmg", (90 * MB, 2 * GB), 150),
    batch("Home/Downloads", 17, &["archive", "photos", "fonts", "export"], "zip", (2 * MB, 1500 * MB), 400),
    batch("Home/Downloads", 26, PAPERS, "pdf", (90 * KB, 12 * MB), 500),
    batch("Home/Downloads", 2, &["linux-desktop", "linux-server"], "iso", (2 * GB, 5 * GB), 300),
    batch("Home/Projects/harbour/src", 44, MODULES, "rs", (2 * KB, 60 * KB), 90),
    batch("Home/Projects/harbour/assets", 70, THINGS, "png", (100 * KB, 9 * MB), 200),
    batch("Home/Projects/harbour/assets", 24, THINGS, "glb", (3 * MB, 80 * MB), 200),
    batch("Home/Projects/harbour/target/debug/deps", 240, THINGS, "rlib", (400 * KB, 90 * MB), 20),
    batch("Home/Projects/harbour/target/debug/incremental", 330, MODULES, "o", (40 * KB, 9 * MB), 10),
    batch("Home/Projects/website/pages", 35, PAPERS, "html", (3 * KB, 90 * KB), 160),
    batch("Applications/Paint Studio", 60, THINGS, "dylib", (2 * MB, 160 * MB), 300),
    batch("Applications/Paint Studio/Brushes", 120, &["brush"], "abr", (300 * KB, 12 * MB), 300),
    batch("Applications/Office", 48, MODULES, "dylib", (4 * MB, 220 * MB), 250),
    batch("Applications/Sound Desk", 90, &["sample"], "wav", (3 * MB, 60 * MB), 600),
    batch("Games/Star Harbour/data", 14, &["world"], "pak", (900 * MB, 4 * GB), 120),
    batch("Games/Star Harbour/video", 8, &["scene"], "mp4", (150 * MB, 900 * MB), 120),
    batch("Games/Paper Kingdoms", 26, THINGS, "pak", (50 * MB, 700 * MB), 800),
    batch("System/Fonts", 110, &["Sans", "Serif", "Mono", "Hand"], "ttf", (90 * KB, 18 * MB), 1000),
    batch("System/Logs", 160, &["system", "network", "power"], "log", (20 * KB, 40 * MB), 45),
    batch("System/Caches", 280, &["cache"], "db", (30 * KB, 50 * MB), 30),
    batch("System/Memory", 4, &["swap"], "", (GB, 4 * GB), 2),
    batch("Virtual machines", 1, &["Linux"], "img", (24 * GB, 30 * GB), 400),
];

const PACKAGES: [&str; 24] = [
    "arrow-keys",
    "bright-colors",
    "clock-words",
    "deep-equal-ish",
    "event-pond",
    "fast-slug",
    "glob-lite",
    "hash-ring",
    "icon-shelf",
    "json-stream",
    "key-chain",
    "lazy-list",
    "markdown-mill",
    "number-words",
    "observe-size",
    "path-parts",
    "queue-up",
    "retry-soon",
    "string-width-ish",
    "tiny-router",
    "url-bits",
    "virtual-rows",
    "wait-for",
    "yaml-mini",
];

struct Made {
    name: String,
    kind: EntryKind,
    disk: u64,
    apparent: u64,
    changed: i64,
}

/// A small random number generator, so the disk is the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Small ones come up more often than big ones, as they do on a disk.
    fn bytes(&mut self, (least, most): (u64, u64)) -> u64 {
        (least as f64 * (most as f64 / least as f64).powf(self.roll())) as u64
    }
}

struct Disk {
    folders: HashMap<PathBuf, Vec<Made>>,
    dice: Dice,
    now: i64,
}

impl Disk {
    fn new() -> Disk {
        let folders = HashMap::from([(PathBuf::from(DISK), Vec::new())]);
        let mut disk = Disk { folders, dice: Dice(SEED), now: i64::from(now()) };
        for batch in &BATCHES {
            disk.fill(batch.folder, batch);
        }
        for package in PACKAGES {
            let folder = format!("Home/Projects/website/node_modules/{package}");
            disk.fill(&folder, &batch("", 1, &["package"], "json", (KB, 6 * KB), 300));
            disk.fill(&format!("{folder}/dist"), &batch("", 14, MODULES, "js", (KB, 400 * KB), 300));
            disk.fill(&format!("{folder}/dist"), &batch("", 14, MODULES, "map", (2 * KB, 900 * KB), 300));
        }
        disk
    }

    fn fill(&mut self, folder: &str, batch: &Batch) {
        let mut path = PathBuf::from(DISK);
        for name in folder.split('/') {
            let inside = path.join(name);
            if !self.folders.contains_key(&inside) {
                let made = Made { name: name.to_owned(), kind: EntryKind::Folder, disk: 0, apparent: 0, changed: 0 };
                self.folders.entry(path).or_default().push(made);
                self.folders.insert(inside.clone(), Vec::new());
            }
            path = inside;
        }
        let files: Vec<Made> = (0..batch.count).map(|place| self.file(batch, place)).collect();
        self.folders.entry(path).or_default().extend(files);
    }

    fn file(&mut self, batch: &Batch, place: usize) -> Made {
        let name = batch.names[place % batch.names.len()];
        let numbered =
            if batch.count > batch.names.len() { format!("{name} {:03}", place + 1) } else { name.to_owned() };
        let name = if batch.ending.is_empty() { numbered } else { format!("{numbered}.{}", batch.ending) };
        let bytes = self.dice.bytes(batch.bytes);
        // The disk of a virtual machine is mostly holes, so it takes less room than it says.
        let apparent = if batch.ending == "img" { bytes * 2 } else { bytes };
        let age = (self.dice.roll() * (batch.oldest * DAY) as f64) as i64;
        let disk = bytes.next_multiple_of(BLOCK);
        Made { name, kind: EntryKind::File, disk, apparent, changed: self.now - age }
    }
}

fn inside(folder: &Path) -> io::Result<&'static [Made]> {
    static MADE: OnceLock<Disk> = OnceLock::new();
    let made = MADE.get_or_init(Disk::new).folders.get(folder);
    made.map(Vec::as_slice).ok_or_else(|| io::ErrorKind::NotFound.into())
}

pub fn folder_changed(folder: &Path) -> io::Result<i64> {
    let changed = |made: &Made| match made.kind {
        EntryKind::Folder => folder_changed(&folder.join(&made.name)).unwrap_or_default(),
        _ => made.changed,
    };
    Ok(inside(folder)?.iter().map(changed).max().unwrap_or_default())
}

#[derive(Default)]
pub struct Lister {}

impl Lister {
    pub fn list(&mut self, folder: &Path, each: &mut dyn FnMut(Entry)) -> io::Result<()> {
        for made in inside(folder)? {
            let changed = match made.kind {
                EntryKind::Folder => folder_changed(&folder.join(&made.name))?,
                _ => made.changed,
            };
            each(Entry {
                name: OsStr::new(&made.name),
                kind: made.kind,
                disk: made.disk,
                apparent: made.apparent,
                changed,
                device: 0,
                file: 0,
                shared: false,
                mount: false,
                online: false,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{DISK, Disk, Lister, folder_changed};
    use crate::listing::EntryKind;

    #[test]
    fn the_made_up_disk_is_the_same_each_time_and_holds_a_few_thousand_files() {
        let mut waiting = vec![PathBuf::from(DISK)];
        let (mut files, mut bytes) = (0, 0);
        while let Some(folder) = waiting.pop() {
            assert!(folder_changed(&folder).expect("it's there") > 0);
            let mut names = Vec::new();
            let listed = Lister::default().list(&folder, &mut |entry| {
                names.push(entry.name.to_owned());
                match entry.kind {
                    EntryKind::Folder => waiting.push(folder.join(entry.name)),
                    _ => (files, bytes) = (files + 1, bytes + entry.disk),
                }
            });
            listed.expect("it's there");
            let count = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), count, "two of the same name in {folder:?}");
        }
        assert!((3000..6000).contains(&files), "{files} files");
        assert!((200_000_000_000..500_000_000_000).contains(&bytes), "{bytes} bytes");
        let again: u64 = Disk::new().folders.values().flatten().map(|made| made.disk).sum();
        assert_eq!(again, bytes);
        assert!(Lister::default().list(Path::new("/elsewhere"), &mut |_| {}).is_err());
    }
}
