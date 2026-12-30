use crate::element::Kind;
use crate::geometry::Axis;
use crate::id::NodeId;
use crate::ui::tree::{Tree, child_id};

/// The way down to something from a group it's in: which child each time, or which row and column of what builds them. In
/// the order they're read.
pub(crate) type Way = Vec<(usize, usize)>;

pub(crate) struct Gathered<'a> {
    pub from: (&'a Way, usize),
    pub to: (&'a Way, usize),
    pub text: String,
    count: usize,
    joint: char,
    /// The one column that's wanted, and the one that's being read.
    only: Option<usize>,
    column: Option<usize>,
}

impl<'a> Gathered<'a> {
    pub(crate) fn new(from: (&'a Way, usize), to: (&'a Way, usize), only: Option<usize>) -> Gathered<'a> {
        Gathered { from, to, text: String::new(), count: 0, joint: '\n', only, column: None }
    }

    fn passes(&self, way: &Way) -> bool {
        let [from, to] = [self.from.0, self.to.0].map(|end| &end[..end.len().min(way.len())]);
        way[..].cmp(from).is_ge() && way[..to.len()].cmp(to).is_le()
    }

    fn rows(&self, way: &Way, count: usize) -> std::ops::Range<usize> {
        let row = |end: &Way| end.strip_prefix(&way[..]).and_then(|rest| rest.first()).map(|(row, _)| *row);
        let last = row(self.to.0).map_or(count, |last| last.saturating_add(1).min(count));
        row(self.from.0).unwrap_or(0).min(last)..last
    }

    fn take(&mut self, way: &Way, text: &str) {
        let cut = |(end, byte): (&Way, usize), otherwise: usize| {
            if end == way { text.floor_char_boundary(byte) } else { otherwise }
        };
        let (start, end) = (cut(self.from, 0), cut(self.to, text.len()));
        if self.count > 0 {
            self.text.push(self.joint);
        }
        self.count += 1;
        self.text.push_str(text.get(start..end).unwrap_or_default());
    }
}

impl<M: Clone> Tree<M> {
    pub(crate) fn way_to(&self, group: NodeId, id: NodeId) -> Option<Way> {
        let mut at = *self.index.get(&id)?;
        let mut way = Way::new();
        while self.at(at).id != group {
            let parent = self.at(at).parent?;
            let place = self.at(parent).children.iter().position(|child| *child == at)?;
            way.push(self.cell_of(parent, place).unwrap_or((place, 0)));
            at = parent;
        }
        way.reverse();
        Some(way)
    }

    /// Rows that haven't been built are for as long as it takes to read them.
    pub(crate) fn gather(&mut self, group: NodeId, gathered: &mut Gathered) {
        let Some(index) = self.index.get(&group).copied() else { return };
        self.reclaim();
        self.gather_from(index, &mut Way::new(), gathered);
    }

    fn gather_from(&mut self, index: usize, way: &mut Way, gathered: &mut Gathered) {
        let node = self.at(index);
        let apart = !way.is_empty() && (node.props.selection_group || node.style.float.is_some());
        if apart || !gathered.passes(way) {
            return;
        }
        let outside = gathered.column;
        gathered.column = node.props.selection_column.or(outside);
        let before = gathered.count;
        let beside = matches!(node.kind, Kind::Line { axis } | Kind::Wrap { axis } if axis == Axis::Horizontal);
        let sideways = matches!(node.kind, Kind::List { axis: Axis::Horizontal, .. });
        let joint = if beside || sideways { '\t' } else { '\n' };
        match &node.kind {
            Kind::Text(content) => {
                if node.props.selectable && (gathered.only.is_none() || gathered.only == gathered.column) {
                    gathered.take(way, &content.text);
                }
            }
            Kind::List { count, .. } => {
                for row in gathered.rows(way, *count) {
                    if gathered.count > before {
                        gathered.joint = joint;
                    }
                    self.gather_cell(index, (row, 0), way, gathered);
                }
            }
            Kind::Grid { rows, columns, .. } => {
                let (rows, columns) = (gathered.rows(way, rows.count()), columns.count());
                for row in rows {
                    let above = gathered.count;
                    for column in 0..columns {
                        if gathered.count > before {
                            gathered.joint = if gathered.count > above { '\t' } else { '\n' };
                        }
                        self.gather_cell(index, (row, column), way, gathered);
                    }
                }
            }
            _ => {
                for (place, child) in node.children.clone().into_iter().enumerate() {
                    if gathered.count > before {
                        gathered.joint = joint;
                    }
                    way.push((place, 0));
                    self.gather_from(child, way, gathered);
                    way.pop();
                }
            }
        }
        gathered.column = outside;
    }

    fn gather_cell(&mut self, index: usize, cell: (usize, usize), way: &mut Way, gathered: &mut Gathered) {
        way.push(cell);
        if gathered.passes(way) {
            let node = self.at(index);
            let built = match &node.kind {
                Kind::List { .. } if (node.rows.0..node.rows.1).contains(&cell.0) => Some(cell.0 - node.rows.0),
                Kind::List { .. } => {
                    node.cells.first().filter(|apart| **apart == cell).map(|_| node.rows.1 - node.rows.0)
                }
                _ => node.cells.iter().position(|known| *known == cell),
            };
            match built.and_then(|place| node.children.get(place).copied()) {
                Some(child) => self.gather_from(child, way, gathered),
                None => self.gather_unbuilt(index, cell, way, gathered),
            }
        }
        way.pop();
    }

    fn gather_unbuilt(&mut self, index: usize, cell: (usize, usize), way: &mut Way, gathered: &mut Gathered) {
        let node = self.at(index);
        let (element, place) = match &node.kind {
            Kind::List { build, .. } => (build(cell.0), cell.0),
            Kind::Grid { build, columns, .. } => (build(cell.0, cell.1), cell.0 * columns.count() + cell.1),
            _ => return,
        };
        let (id, shown) = (node.id, node.children.clone());
        let outer = self.boundary.replace(index);
        let handed_down = self.context_at(index, true);
        let outside = std::mem::replace(&mut self.context, handed_down);
        self.epoch += 1;
        self.keep_seen(id, shown);
        let (own, scope) = child_id(id, &self.at(index).scope.rows(id), &element, place);
        let child = self.reconcile(Some(index), &element, own, &scope);
        self.gather_from(child, way, gathered);
        self.unmount(child);
        self.reclaim();
        self.context = outside;
        self.boundary = outer;
    }
}
