use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

use web_time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "macos")]
use crate::listing::macos::Lister;
#[cfg(target_os = "linux")]
use crate::listing::portable::Lister;
#[cfg(target_arch = "wasm32")]
use crate::listing::pretend::Lister;
#[cfg(windows)]
use crate::listing::windows::Lister;
use crate::listing::{Entry, EntryKind};
use crate::platform::{at_once, folder_changed};
use crate::privacy::Privacy;
use crate::tree::{Folder, FolderIndex, HardLink, Kinds, NOT_A_FOLDER, Node, NodeIndex, ROOT, Skipped, Tree};

const MOST_THREADS: usize = 6;
const NAME_LIMIT: u64 = u32::MAX as u64;

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub folders: AtomicU64,
    pub bytes: AtomicU64,
    pub unread: AtomicU64,
    pub cancelled: AtomicBool,
    current: Mutex<PathBuf>,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn current(&self) -> PathBuf {
        held(&self.current).clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    Cancelled,
    Unreadable(io::ErrorKind),
    TooManyNames,
}

struct Job {
    path: PathBuf,
    folder: FolderIndex,
}

#[derive(Default)]
struct Waiting {
    jobs: Vec<Job>,
    busy: usize,
}

struct Shared<'a> {
    waiting: Mutex<Waiting>,
    more: Condvar,
    folders: AtomicU32,
    progress: &'a Progress,
    privacy: &'a Privacy,
}

struct Found {
    nodes: Vec<Node>,
    changed: Vec<u32>,
    names: Vec<u8>,
    kinds: Kinds,
    links: Vec<HardLink>,
    skipped: Vec<(NodeIndex, Skipped)>,
    failed: Vec<(FolderIndex, Skipped)>,
    made: Vec<(FolderIndex, NodeIndex)>,
    filled: Vec<Folder>,
    filled_folders: Vec<FolderIndex>,
}

impl Found {
    fn new() -> Found {
        Found {
            nodes: Vec::new(),
            changed: Vec::new(),
            names: Vec::new(),
            kinds: Kinds::new(),
            links: Vec::new(),
            skipped: Vec::new(),
            failed: Vec::new(),
            made: Vec::new(),
            filled: Vec::new(),
            filled_folders: Vec::new(),
        }
    }
}

fn held<Held>(lock: &Mutex<Held>) -> MutexGuard<'_, Held> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn why(error: &io::Error) -> Skipped {
    if error.kind() == io::ErrorKind::PermissionDenied { Skipped::Denied } else { Skipped::Failed }
}

fn seconds(changed: i64) -> u32 {
    changed.clamp(0, i64::from(u32::MAX)) as u32
}

pub fn now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| seconds(since.as_secs() as i64))
}

impl Shared<'_> {
    fn next(&self) -> Option<Job> {
        let mut waiting = held(&self.waiting);
        loop {
            if self.progress.is_cancelled() {
                return None;
            }
            if let Some(job) = waiting.jobs.pop() {
                waiting.busy += 1;
                return Some(job);
            }
            if waiting.busy == 0 {
                return None;
            }
            waiting = self.more.wait(waiting).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn done(&self, jobs: &mut Vec<Job>) {
        let mut waiting = held(&self.waiting);
        waiting.busy -= 1;
        let finished = waiting.busy == 0 && waiting.jobs.is_empty() && jobs.is_empty();
        let several = jobs.len() > 1;
        waiting.jobs.append(jobs);
        drop(waiting);
        if finished || several || self.progress.is_cancelled() {
            self.more.notify_all();
        }
    }

    fn work(&self) -> Found {
        let mut lister = Lister::default();
        let mut found = Found::new();
        let mut jobs = Vec::new();
        while let Some(job) = self.next() {
            if let Err(error) = self.read(&job, &mut lister, &mut found, &mut jobs) {
                found.failed.push((job.folder, why(&error)));
                self.progress.unread.fetch_add(1, Ordering::Relaxed);
            }
            self.done(&mut jobs);
        }
        found
    }

    fn read(&self, job: &Job, lister: &mut Lister, found: &mut Found, jobs: &mut Vec<Job>) -> io::Result<()> {
        if let Ok(mut current) = self.progress.current.try_lock() {
            current.clone_from(&job.path);
        }
        let first = found.nodes.len() as NodeIndex;
        let mut bytes = 0;
        let read = lister.list(&job.path, &mut |entry| {
            bytes += entry.disk;
            self.add(entry, job, found, jobs);
        });
        let count = found.nodes.len() as u32 - first;
        found.filled.push(Folder { node: ROOT, first, count });
        found.filled_folders.push(job.folder);
        self.progress.files.fetch_add(u64::from(count) - jobs.len() as u64, Ordering::Relaxed);
        self.progress.folders.fetch_add(1, Ordering::Relaxed);
        self.progress.bytes.fetch_add(bytes, Ordering::Relaxed);
        read
    }

    fn add(&self, entry: Entry, job: &Job, found: &mut Found, jobs: &mut Vec<Job>) {
        let name = entry.name.as_encoded_bytes();
        let place = found.nodes.len() as NodeIndex;
        let is_folder = entry.kind == EntryKind::Folder;
        let folder = if is_folder { self.folders.fetch_add(1, Ordering::Relaxed) } else { NOT_A_FOLDER };
        let kind = if entry.kind == EntryKind::File { found.kinds.of_name(name) } else { 0 };
        let mut node = Node::new(job.folder, folder, found.names.len() as u32, name.len(), kind);
        found.names.extend_from_slice(name);
        if is_folder {
            found.made.push((folder, place));
            let path = job.path.join(entry.name);
            let skipped = match () {
                () if entry.mount => Some(Skipped::Mount),
                () if entry.online => Some(Skipped::Online),
                () if self.privacy.would_ask(&path) => Some(Skipped::Private),
                () => None,
            };
            match skipped {
                Some(why) => found.skipped.push((place, why)),
                None => jobs.push(Job { path, folder }),
            }
        } else {
            node.disk = entry.disk;
            node.apparent = entry.apparent;
            if entry.kind == EntryKind::Symlink {
                node.mark_symlink();
            }
            if entry.shared {
                found.links.push(HardLink { device: entry.device, file: entry.file, node: place });
            }
        }
        found.nodes.push(node);
        found.changed.push(seconds(entry.changed));
    }
}

pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, usize::from).min(MOST_THREADS)
}

pub fn scan(root: &Path, privacy: &Privacy, progress: &Progress, threads: usize) -> Result<Tree, Stopped> {
    let own_changed = folder_changed(root).map_err(|error| Stopped::Unreadable(error.kind()))?;
    let shared = Shared {
        waiting: Mutex::new(Waiting { jobs: vec![Job { path: root.to_owned(), folder: 0 }], busy: 0 }),
        more: Condvar::new(),
        folders: AtomicU32::new(1),
        progress,
        privacy,
    };
    let found: Vec<Found> = at_once(0..threads.max(1), |_| shared.work());
    if progress.is_cancelled() {
        return Err(Stopped::Cancelled);
    }
    let folder_count = shared.folders.load(Ordering::Relaxed) as usize;
    join(root, seconds(own_changed), folder_count, found)
}

fn join(root: &Path, own_changed: u32, folder_count: usize, found: Vec<Found>) -> Result<Tree, Stopped> {
    let name_bytes: usize = found.iter().map(|part| part.names.len()).sum();
    if name_bytes as u64 > NAME_LIMIT {
        return Err(Stopped::TooManyNames);
    }
    let node_count = 1 + found.iter().map(|part| part.nodes.len()).sum::<usize>();
    let mut tree = Tree {
        root: root.to_owned(),
        nodes: Vec::with_capacity(node_count),
        changed: Vec::with_capacity(node_count),
        folders: vec![Folder::default(); folder_count],
        names: Vec::with_capacity(name_bytes),
        scanned_at: now(),
        ..Tree::default()
    };
    tree.nodes.push(Node::new(0, 0, 0, 0, 0));
    tree.changed.push(own_changed);
    let mut kinds = Kinds::new();
    let mut failed = Vec::new();
    for part in found {
        let nodes_before = tree.nodes.len() as NodeIndex;
        let names_before = tree.names.len() as u32;
        let own_kinds: Vec<u16> = part.kinds.names.iter().map(|kind| kinds.place(kind)).collect();
        tree.nodes.extend(part.nodes.into_iter().map(|mut node| {
            node.name_at += names_before;
            node.kind = own_kinds[usize::from(node.kind)];
            node
        }));
        tree.changed.extend_from_slice(&part.changed);
        tree.names.extend_from_slice(&part.names);
        for (folder, node) in part.made {
            tree.folders[folder as usize].node = node + nodes_before;
        }
        for (folder, filled) in part.filled_folders.into_iter().zip(part.filled) {
            let folder = &mut tree.folders[folder as usize];
            (folder.first, folder.count) = (filled.first + nodes_before, filled.count);
        }
        tree.links.extend(part.links.into_iter().map(|link| HardLink { node: link.node + nodes_before, ..link }));
        tree.skipped.extend(part.skipped.into_iter().map(|(node, why)| (node + nodes_before, why)));
        failed.extend(part.failed);
    }
    let failed = failed.into_iter().map(|(folder, why)| (tree.folders[folder as usize].node, why));
    tree.skipped.extend(failed);
    if let Some((_, why)) = tree.skipped.iter().find(|(node, why)| *node == ROOT && why.is_a_failure()) {
        let kind = if *why == Skipped::Denied { io::ErrorKind::PermissionDenied } else { io::ErrorKind::Other };
        return Err(Stopped::Unreadable(kind));
    }
    tree.kinds = kinds.names;
    tree.settle_links();
    Ok(tree)
}
