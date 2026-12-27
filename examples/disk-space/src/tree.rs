use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::PathBuf;

pub type NodeIndex = u32;
pub type FolderIndex = u32;

pub const ROOT: NodeIndex = 0;
pub const NOT_A_FOLDER: FolderIndex = FolderIndex::MAX;
pub const NO_KIND: u16 = 0;

const NAME_BITS: u32 = 12;
const NAME_MASK: u16 = (1 << NAME_BITS) - 1;
const COUNTED_ELSEWHERE: u16 = 1 << 12;
const SYMLINK: u16 = 1 << 13;

#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub disk: u64,
    pub apparent: u64,
    pub parent: FolderIndex,
    pub folder: FolderIndex,
    pub name_at: u32,
    name_and_flags: u16,
    pub kind: u16,
}

impl Node {
    pub fn new(parent: FolderIndex, folder: FolderIndex, name_at: u32, name_length: usize, kind: u16) -> Node {
        debug_assert!(name_length <= usize::from(NAME_MASK));
        let name_and_flags = (name_length as u16) & NAME_MASK;
        Node { disk: 0, apparent: 0, parent, folder, name_at, name_and_flags, kind }
    }

    pub fn is_folder(&self) -> bool {
        self.folder != NOT_A_FOLDER
    }

    pub fn name_length(&self) -> usize {
        usize::from(self.name_and_flags & NAME_MASK)
    }

    pub fn counted_elsewhere(&self) -> bool {
        self.name_and_flags & COUNTED_ELSEWHERE != 0
    }

    pub fn is_symlink(&self) -> bool {
        self.name_and_flags & SYMLINK != 0
    }

    pub fn mark_symlink(&mut self) {
        self.name_and_flags |= SYMLINK;
    }

    pub fn size(&self, measure: Measure) -> u64 {
        match measure {
            _ if self.counted_elsewhere() => 0,
            Measure::Disk => self.disk,
            Measure::Apparent => self.apparent,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Measure {
    #[default]
    Disk,
    Apparent,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Folder {
    pub node: NodeIndex,
    pub first: NodeIndex,
    pub count: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct HardLink {
    pub device: u64,
    pub file: u64,
    pub node: NodeIndex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skipped {
    Denied,
    Failed,
    Mount,
    Private,
    Online,
}

impl Skipped {
    pub fn words(self) -> &'static str {
        match self {
            Skipped::Denied => "No permission to read it",
            Skipped::Failed => "It couldn't be read",
            Skipped::Mount => "Another disk, not followed",
            Skipped::Private => "Private, and the system would ask first",
            Skipped::Online => "Only online, not on this disk",
        }
    }

    pub fn is_a_failure(self) -> bool {
        matches!(self, Skipped::Denied | Skipped::Failed)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    pub changed: Vec<u32>,
    pub folders: Vec<Folder>,
    pub names: Vec<u8>,
    pub kinds: Vec<Box<str>>,
    pub links: Vec<HardLink>,
    pub skipped: Vec<(NodeIndex, Skipped)>,
    pub scanned_at: u32,
}

#[derive(Default)]
pub struct Kinds {
    pub names: Vec<Box<str>>,
    places: HashMap<Box<str>, u16>,
}

const LONGEST_KIND: usize = 12;

impl Kinds {
    pub fn new() -> Kinds {
        Kinds { names: vec!["".into()], places: HashMap::new() }
    }

    pub fn place(&mut self, kind: &str) -> u16 {
        if kind.is_empty() {
            return NO_KIND;
        }
        if let Some(place) = self.places.get(kind) {
            return *place;
        }
        let Ok(place) = u16::try_from(self.names.len()) else { return NO_KIND };
        self.names.push(kind.into());
        self.places.insert(kind.into(), place);
        place
    }

    pub fn of_name(&mut self, name: &[u8]) -> u16 {
        let Some(dot) = name.iter().rposition(|byte| *byte == b'.').filter(|dot| *dot > 0) else { return NO_KIND };
        let ending = &name[dot + 1..];
        let plain = ending.iter().all(u8::is_ascii_alphanumeric) && !ending.iter().all(u8::is_ascii_digit);
        if !plain || ending.len() > LONGEST_KIND {
            return NO_KIND;
        }
        let mut lower = [0; LONGEST_KIND];
        let lower = &mut lower[..ending.len()];
        lower.copy_from_slice(ending);
        lower.make_ascii_lowercase();
        std::str::from_utf8(lower).map_or(NO_KIND, |kind| self.place(kind))
    }
}

impl Tree {
    pub fn node(&self, node: NodeIndex) -> &Node {
        &self.nodes[node as usize]
    }

    pub fn name_bytes(&self, node: NodeIndex) -> &[u8] {
        let node = self.node(node);
        &self.names[node.name_at as usize..node.name_at as usize + node.name_length()]
    }

    fn name_os(&self, node: NodeIndex) -> &OsStr {
        // SAFETY: `names` holds only whole names that came from `OsStr::as_encoded_bytes` in this process.
        unsafe { OsStr::from_encoded_bytes_unchecked(self.name_bytes(node)) }
    }

    pub fn name(&self, node: NodeIndex) -> String {
        if node == ROOT {
            let own = self.root.file_name().unwrap_or(self.root.as_os_str());
            return own.to_string_lossy().into_owned();
        }
        self.name_os(node).to_string_lossy().into_owned()
    }

    pub fn parent(&self, node: NodeIndex) -> Option<NodeIndex> {
        (node != ROOT).then(|| self.folders[self.node(node).parent as usize].node)
    }

    pub fn upward(&self, node: NodeIndex) -> impl Iterator<Item = NodeIndex> {
        std::iter::successors(Some(node), |at| self.parent(*at))
    }

    pub fn line_to(&self, node: NodeIndex) -> Vec<NodeIndex> {
        let mut line: Vec<NodeIndex> = self.upward(node).collect();
        line.reverse();
        line
    }

    pub fn is_within(&self, node: NodeIndex, folder: NodeIndex) -> bool {
        self.upward(node).any(|at| at == folder)
    }

    pub fn path(&self, node: NodeIndex) -> PathBuf {
        let mut path = self.root.clone();
        for step in self.line_to(node).into_iter().skip(1) {
            path.push(self.name_os(step));
        }
        path
    }

    pub fn path_from_root(&self, node: NodeIndex) -> String {
        let names: Vec<String> = self.line_to(node).into_iter().skip(1).map(|step| self.name(step)).collect();
        names.join("/")
    }

    pub fn folder(&self, node: NodeIndex) -> Option<&Folder> {
        self.folders.get(self.node(node).folder as usize)
    }

    pub fn children(&self, folder: &Folder) -> std::ops::Range<NodeIndex> {
        folder.first..folder.first + folder.count
    }

    pub fn counterpart(&self, node: NodeIndex, other: &Tree) -> Option<NodeIndex> {
        let mut at = ROOT;
        for step in self.line_to(node).into_iter().skip(1) {
            let name = self.name_bytes(step);
            at = other.children(other.folder(at)?).find(|child| other.name_bytes(*child) == name)?;
        }
        Some(at)
    }

    pub fn nearest_counterpart(&self, node: NodeIndex, other: &Tree) -> NodeIndex {
        self.upward(node).find_map(|at| self.counterpart(at, other)).unwrap_or(ROOT)
    }

    pub fn file_count(&self) -> usize {
        self.nodes.len() - self.folders.len()
    }

    #[cfg(test)]
    pub fn bytes_in_memory(&self) -> usize {
        self.nodes.capacity() * size_of::<Node>()
            + self.changed.capacity() * size_of::<u32>()
            + self.folders.capacity() * size_of::<Folder>()
            + self.names.capacity()
            + self.links.capacity() * size_of::<HardLink>()
    }

    /// Counts each file with several names once, at the name whose path sorts first, so every scan agrees.
    pub fn settle_links(&mut self) {
        self.links.sort_unstable_by_key(|link| (link.device, link.file, link.node));
        let mut links = std::mem::take(&mut self.links);
        for names in links.chunk_by_mut(|one, other| (one.device, one.file) == (other.device, other.file)) {
            let first = names.iter().map(|link| link.node).min_by(|one, other| self.by_path(*one, *other));
            for link in names.iter() {
                let node = &mut self.nodes[link.node as usize];
                node.name_and_flags &= !COUNTED_ELSEWHERE;
                if Some(link.node) != first {
                    node.name_and_flags |= COUNTED_ELSEWHERE;
                }
            }
        }
        links.shrink_to_fit();
        self.links = links;
    }

    fn by_path(&self, one: NodeIndex, other: NodeIndex) -> Ordering {
        let names = |node: NodeIndex| self.line_to(node).into_iter().map(|step| self.name_bytes(step));
        names(one).cmp(names(other))
    }

    pub fn with_folder(&self, replaced: NodeIndex, newer: &Tree) -> Tree {
        let mut kinds = Kinds::new();
        for kind in self.kinds.iter().skip(1) {
            kinds.place(kind);
        }
        let newer_kinds: Vec<u16> = newer.kinds.iter().map(|kind| kinds.place(kind)).collect();
        let mut copy = Copy {
            made: Tree { root: self.root.clone(), scanned_at: self.scanned_at, ..Tree::default() },
            places: [vec![ROOT; self.nodes.len()], vec![ROOT; newer.nodes.len()]],
        };
        copy.made.nodes.reserve(self.nodes.len());
        copy.made.changed.reserve(self.nodes.len());
        copy.made.names.reserve(self.names.len());
        let mut gone = vec![true; self.nodes.len()];
        gone[ROOT as usize] = false;
        copy.made.nodes.push(Node { folder: 0, ..self.nodes[ROOT as usize] });
        copy.made.changed.push(self.changed[ROOT as usize]);
        copy.made.folders.push(Folder { node: ROOT, ..Folder::default() });

        let mut waiting = vec![(0, ROOT, 0)];
        while let Some((side, node, into)) = waiting.pop() {
            let (side, node) = if side == 0 && node == replaced { (1, ROOT) } else { (side, node) };
            let from = if side == 0 { self } else { newer };
            let Some(folder) = from.folder(node) else { continue };
            let first = copy.made.nodes.len() as NodeIndex;
            copy.made.folders[into as usize].first = first;
            copy.made.folders[into as usize].count = folder.count;
            for child in from.children(folder) {
                let mut copied = *from.node(child);
                let place = copy.made.nodes.len() as NodeIndex;
                copy.places[side][child as usize] = place;
                copied.parent = into;
                copied.name_at = copy.made.names.len() as u32;
                copy.made.names.extend_from_slice(from.name_bytes(child));
                if side == 0 {
                    gone[child as usize] = false;
                } else {
                    copied.kind = newer_kinds[usize::from(copied.kind)];
                }
                if copied.is_folder() {
                    copied.folder = copy.made.folders.len() as FolderIndex;
                    copy.made.folders.push(Folder { node: place, ..Folder::default() });
                    waiting.push((side, child, copied.folder));
                }
                copy.made.nodes.push(copied);
                copy.made.changed.push(from.changed[child as usize]);
            }
        }
        let Copy { mut made, places } = copy;
        let replaced_at = places[0][replaced as usize];
        made.changed[replaced_at as usize] = newer.changed[ROOT as usize];
        let old_place = |node: NodeIndex| (!gone[node as usize]).then(|| places[0][node as usize]);
        let new_place = |node: NodeIndex| if node == ROOT { replaced_at } else { places[1][node as usize] };
        let old_links = self.links.iter().filter_map(|link| Some(HardLink { node: old_place(link.node)?, ..*link }));
        made.links = old_links.collect();
        made.links.extend(newer.links.iter().map(|link| HardLink { node: new_place(link.node), ..*link }));
        let kept = self.skipped.iter().filter(|(node, _)| *node != replaced);
        made.skipped = kept.filter_map(|(node, why)| Some((old_place(*node)?, *why))).collect();
        made.skipped.extend(newer.skipped.iter().map(|(node, why)| (new_place(*node), *why)));
        made.kinds = kinds.names;
        made.settle_links();
        made
    }
}

struct Copy {
    made: Tree,
    places: [Vec<NodeIndex>; 2],
}
