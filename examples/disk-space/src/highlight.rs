use std::collections::BTreeSet;

use crate::arrange::{Arranged, Total};
use crate::tree::{NodeIndex, ROOT, Tree};

const MOST_LISTED: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub words: String,
    pub kinds: BTreeSet<Box<str>>,
}

impl Query {
    pub fn is_empty(&self) -> bool {
        self.words.trim().is_empty() && self.kinds.is_empty()
    }
}

#[derive(Debug)]
enum Pattern {
    Anything,
    Holds(Vec<u8>),
    Wild(Vec<char>),
}

impl Pattern {
    fn new(words: &str) -> Pattern {
        let words = words.trim().to_lowercase();
        match words.as_str() {
            "" => Pattern::Anything,
            _ if words.contains(['*', '?']) => Pattern::Wild(words.chars().collect()),
            _ => Pattern::Holds(words.into_bytes()),
        }
    }

    fn matches(&self, name: &[u8]) -> bool {
        match self {
            Pattern::Anything => true,
            Pattern::Holds(words) if name.is_ascii() => {
                name.len() >= words.len() && name.windows(words.len()).any(|part| part.eq_ignore_ascii_case(words))
            }
            Pattern::Holds(words) => {
                let name = String::from_utf8_lossy(name).to_lowercase();
                name.as_bytes().windows(words.len()).any(|part| part == words)
            }
            Pattern::Wild(pattern) => {
                let name: Vec<char> = String::from_utf8_lossy(name).to_lowercase().chars().collect();
                fits(pattern, &name)
            }
        }
    }
}

fn fits(pattern: &[char], name: &[char]) -> bool {
    let (mut at, mut along) = (0, 0);
    let mut retry = None;
    while along < name.len() {
        match pattern.get(at) {
            Some('*') => {
                retry = Some((at + 1, along));
                at += 1;
            }
            Some(wanted) if *wanted == '?' || *wanted == name[along] => {
                at += 1;
                along += 1;
            }
            _ => {
                let Some((after, from)) = retry else { return false };
                retry = Some((after, from + 1));
                (at, along) = (after, from + 1);
            }
        }
    }
    pattern[at..].iter().all(|left| *left == '*')
}

#[derive(Debug, Default)]
pub struct Highlight {
    lit: Vec<u64>,
    pub total: Total,
    pub biggest: Vec<NodeIndex>,
}

impl Highlight {
    pub fn new(tree: &Tree, arranged: &Arranged, query: &Query) -> Highlight {
        let pattern = Pattern::new(&query.words);
        let kinds: Vec<bool> =
            tree.kinds.iter().map(|kind| query.kinds.is_empty() || query.kinds.contains(kind)).collect();
        let mut highlight = Highlight { lit: vec![0; tree.nodes.len().div_ceil(64)], ..Highlight::default() };
        let mut inside = vec![matches!(pattern, Pattern::Anything); tree.folders.len()];
        let mut found = Vec::new();
        for (at, folder) in tree.folders.iter().enumerate() {
            let within = inside[at];
            for child in tree.children(folder) {
                let node = tree.node(child);
                let named = within || pattern.matches(tree.name_bytes(child));
                if node.is_folder() {
                    inside[node.folder as usize] = named;
                    continue;
                }
                let total = arranged.total(tree, child);
                if named && kinds[usize::from(node.kind)] && total.files > 0 {
                    highlight.light(child);
                    highlight.total.bytes += total.bytes;
                    highlight.total.files += 1;
                    found.push((total.bytes, child));
                }
            }
        }
        for folder in tree.folders.iter().skip(1).rev().filter(|folder| folder.count > 0) {
            if tree.children(folder).any(|child| highlight.is_lit(child)) {
                highlight.light(folder.node);
            }
        }
        if highlight.total.files > 0 {
            highlight.light(ROOT);
        }
        let first = |found: &(u64, NodeIndex)| (std::cmp::Reverse(found.0), found.1);
        if found.len() > MOST_LISTED {
            found.select_nth_unstable_by_key(MOST_LISTED, first);
            found.truncate(MOST_LISTED);
        }
        found.sort_unstable_by_key(first);
        highlight.biggest = found.into_iter().map(|(_, node)| node).collect();
        highlight
    }

    fn light(&mut self, node: NodeIndex) {
        self.lit[node as usize / 64] |= 1 << (node % 64);
    }

    pub fn is_lit(&self, node: NodeIndex) -> bool {
        self.lit[node as usize / 64] & (1 << (node % 64)) != 0
    }
}
