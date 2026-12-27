use std::cmp::Ordering;

use crate::platform::at_once;
use crate::tree::{Measure, NodeIndex, ROOT, Tree};

const THREADS: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Column {
    Name,
    #[default]
    Size,
    Files,
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sorting {
    pub column: Column,
    pub descending: bool,
}

impl Default for Sorting {
    fn default() -> Sorting {
        Sorting { column: Column::Size, descending: true }
    }
}

impl Sorting {
    pub fn pressed(self, column: Column) -> Sorting {
        match column == self.column {
            true => Sorting { column, descending: !self.descending },
            false => Sorting { column, descending: column != Column::Name },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub measure: Measure,
    pub smallest: u64,
    pub sorting: Sorting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Total {
    pub bytes: u64,
    pub files: u64,
}

impl Total {
    fn add(&mut self, other: Total) {
        self.bytes += other.bytes;
        self.files += other.files;
    }
}

#[derive(Debug, Default)]
pub struct Arranged {
    pub choices: Choices,
    pub totals: Vec<Total>,
    pub kinds: Vec<Total>,
    pub ignored: Total,
    by_size: Vec<NodeIndex>,
    by_choice: Vec<NodeIndex>,
    shown: Vec<u32>,
}

impl Arranged {
    pub fn new(tree: &Tree, choices: Choices) -> Arranged {
        let mut totals = vec![Total::default(); tree.folders.len()];
        let mut kinds = vec![Total::default(); tree.kinds.len()];
        let mut ignored = Total::default();
        for node in tree.nodes.iter().skip(1).filter(|node| !node.is_folder()) {
            let own = Total { bytes: node.size(choices.measure), files: 1 };
            if own.bytes < choices.smallest {
                ignored.add(own);
                continue;
            }
            totals[node.parent as usize].add(own);
            kinds[usize::from(node.kind)].add(own);
        }
        for folder in (1..totals.len()).rev() {
            let own = totals[folder];
            totals[tree.node(tree.folders[folder].node).parent as usize].add(own);
        }
        let mut arranged = Arranged { choices, totals, kinds, ignored, ..Arranged::default() };
        let is_shown = |node: NodeIndex| choices.smallest == 0 || arranged.is_shown(tree, node);
        let (by_size, shown) = ordered(tree, |children| {
            let shown = keep_first(children, is_shown);
            let size = |node: &NodeIndex| std::cmp::Reverse(arranged.size(tree, *node));
            children[..shown].sort_by_cached_key(size);
            shown
        });
        let sorting = choices.sorting;
        let by_choice = if sorting == Sorting::default() {
            Vec::new()
        } else {
            let (by_choice, _) = ordered(tree, |children| {
                let shown = keep_first(children, is_shown);
                sort(&arranged, tree, sorting, &mut children[..shown]);
                shown
            });
            by_choice
        };
        arranged.by_size = by_size;
        arranged.by_choice = by_choice;
        arranged.shown = shown;
        arranged
    }

    fn is_shown(&self, tree: &Tree, node: NodeIndex) -> bool {
        self.total(tree, node).files > 0
    }

    pub fn total(&self, tree: &Tree, node: NodeIndex) -> Total {
        let about = tree.node(node);
        if about.is_folder() {
            return self.totals[about.folder as usize];
        }
        let bytes = about.size(self.choices.measure);
        Total { bytes, files: u64::from(bytes >= self.choices.smallest) }
    }

    pub fn size(&self, tree: &Tree, node: NodeIndex) -> u64 {
        self.total(tree, node).bytes
    }

    pub fn whole(&self) -> Total {
        self.totals.first().copied().unwrap_or_default()
    }

    fn part<'a>(&self, tree: &Tree, order: &'a [NodeIndex], node: NodeIndex) -> &'a [NodeIndex] {
        let Some(folder) = tree.folder(node) else { return &[] };
        let shown = self.shown[tree.node(node).folder as usize];
        // The root isn't in the order, so everything else is one place earlier.
        let first = (folder.first as usize).saturating_sub(1);
        &order[first..first + shown as usize]
    }

    pub fn biggest_first(&self, tree: &Tree, folder: NodeIndex) -> &[NodeIndex] {
        self.part(tree, &self.by_size, folder)
    }

    pub fn in_order(&self, tree: &Tree, folder: NodeIndex) -> &[NodeIndex] {
        let order = if self.by_choice.is_empty() { &self.by_size } else { &self.by_choice };
        self.part(tree, order, folder)
    }

    #[cfg(test)]
    pub fn bytes_in_memory(&self) -> usize {
        self.totals.capacity() * size_of::<Total>()
            + (self.by_size.capacity() + self.by_choice.capacity() + self.shown.capacity()) * size_of::<u32>()
    }
}

fn keep_first(children: &mut [NodeIndex], keep: impl Fn(NodeIndex) -> bool) -> usize {
    let mut kept = 0;
    for at in 0..children.len() {
        if keep(children[at]) {
            children.swap(kept, at);
            kept += 1;
        }
    }
    kept
}

fn sort(arranged: &Arranged, tree: &Tree, sorting: Sorting, children: &mut [NodeIndex]) {
    let by_name = |one: &NodeIndex, other: &NodeIndex| {
        let lower = |node: NodeIndex| tree.name_bytes(node).iter().map(u8::to_ascii_lowercase);
        lower(*one).cmp(lower(*other))
    };
    let by_column = |one: &NodeIndex, other: &NodeIndex| match sorting.column {
        Column::Name => by_name(one, other),
        Column::Size => arranged.size(tree, *one).cmp(&arranged.size(tree, *other)),
        Column::Files => arranged.total(tree, *one).files.cmp(&arranged.total(tree, *other).files),
        Column::Changed => tree.changed[*one as usize].cmp(&tree.changed[*other as usize]),
    };
    let turned = |order: Ordering| if sorting.descending { order.reverse() } else { order };
    children.sort_unstable_by(|one, other| turned(by_column(one, other)).then_with(|| by_name(one, other)));
}

fn ordered(tree: &Tree, arrange: impl Fn(&mut [NodeIndex]) -> usize + Sync) -> (Vec<NodeIndex>, Vec<u32>) {
    let mut order: Vec<NodeIndex> = (ROOT + 1..tree.nodes.len() as NodeIndex).collect();
    let mut shown = vec![0; tree.folders.len()];
    let mut folders: Vec<u32> =
        (0..tree.folders.len() as u32).filter(|at| tree.folders[*at as usize].count > 0).collect();
    folders.sort_unstable_by_key(|at| tree.folders[*at as usize].first);
    let goal = order.len().div_ceil(THREADS).max(4096);
    let mut parts = Vec::new();
    let mut rest = order.as_mut_slice();
    let mut folders = folders.as_slice();
    while !folders.is_empty() {
        let mut nodes = 0;
        let mut taken = 0;
        while taken < folders.len() && nodes < goal {
            nodes += tree.folders[folders[taken] as usize].count as usize;
            taken += 1;
        }
        let (mine, others) = folders.split_at(taken);
        let (part, after) = std::mem::take(&mut rest).split_at_mut(nodes);
        (folders, rest) = (others, after);
        parts.push((mine, part));
    }
    let counted = at_once(parts, |(mine, mut part)| {
        let mut counts = Vec::with_capacity(mine.len());
        for folder in mine {
            let count = tree.folders[*folder as usize].count as usize;
            let (children, after) = std::mem::take(&mut part).split_at_mut(count);
            counts.push((*folder, arrange(children) as u32));
            part = after;
        }
        counts
    });
    for (folder, count) in counted.into_iter().flatten() {
        shown[folder as usize] = count;
    }
    (order, shown)
}
