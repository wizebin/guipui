use crate::event::{CellEvent, PointerPhase};
use crate::geometry::{Axis, Point};
use crate::id::NodeId;
use crate::ui::layout::Node;
use crate::ui::{Press, Ui};

/// A press on the cells of a grid or a list.
#[derive(Clone, Copy)]
pub(super) struct Celled {
    pub holder: NodeId,
    cell: (usize, usize),
    inside: bool,
    /// Whether it began in what stays put, down and across.
    pinned: [bool; 2],
}

impl Celled {
    /// Whether it began in what doesn't scroll this way.
    pub fn stays_put(&self, axis: Axis) -> bool {
        self.pinned[usize::from(axis == Axis::Horizontal)]
    }
}

struct Near {
    cell: (usize, usize),
    pinned: [bool; 2],
    inside: bool,
}

impl<M: Clone + 'static> Ui<M> {
    /// The cell nearest to somewhere. One that stays put is only taken where the rest are at their start, or the press
    /// began in one, as it's in the way of what's scrolled under it.
    fn cell_near(&self, holder: usize, position: Point, began: Option<[bool; 2]>) -> Option<Near> {
        let nodes = &self.layout.nodes;
        let at = self.local_point(holder, position).unwrap_or(position);
        let scrolled = |axis: Axis| nodes[holder].track(axis).is_some_and(|info| info.offset > 0.5);
        let barred = [Axis::Vertical, Axis::Horizontal].map(scrolled);
        let taken = |node: &&Node<M>| {
            let pinned = [node.pinned_y, node.pinned_x];
            began.is_none_or(|began| (0..2).all(|side| !pinned[side] || began[side] || !barred[side]))
        };
        // Its far edge is already the next one's, as it is for what the pointer is over.
        let past = |at: f32, end: f32| if at < end { 0.0 } else { (at - end).max(f32::MIN_POSITIVE) };
        let apart = |at: f32, start: f32, end: f32| (start - at).max(past(at, end));
        let away = |node: &Node<M>| {
            let rect = node.visible_rect();
            (apart(at.y, rect.y, rect.bottom()), apart(at.x, rect.x, rect.right()))
        };
        let cells = nodes[holder + 1..].iter().take_while(|node| node.parent.is_some_and(|parent| parent >= holder));
        let headings = self.tree.headings(nodes[holder].id);
        let cells = cells.filter(|node| node.parent == Some(holder) && node.is_visible());
        let cells = cells.filter(|node| node.cell.is_some_and(|(row, _)| row >= headings));
        let near = cells.filter(taken).map(|node| (away(node), node)).min_by(|(one, first), (other, second)| {
            let drawn_over = (second.pinned_x, second.pinned_y).cmp(&(first.pinned_x, first.pinned_y));
            one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1)).then(drawn_over)
        });
        near.and_then(|(away, node)| {
            let (row, column) = node.cell?;
            Some(Near {
                cell: (row - headings, column),
                pinned: [node.pinned_y, node.pinned_x],
                inside: away == (0.0, 0.0),
            })
        })
    }

    fn tell_cells(
        &mut self,
        celled: Celled,
        press: &Press,
        (phase, cancelled): (PointerPhase, bool),
        messages: &mut Vec<M>,
    ) -> bool {
        let node = self.layout.get(celled.holder).filter(|node| !node.disabled);
        let Some(told) = node.and_then(|node| node.handlers.as_ref()?.cells.clone()) else { return false };
        let (row, column) = celled.cell;
        let action = told(&CellEvent {
            phase,
            cancelled,
            row,
            column,
            inside: celled.inside,
            clicks: press.clicks,
            modifiers: self.modifiers,
        });
        let heard = !matches!(action, crate::component::Action::Nothing);
        self.act(action, messages);
        heard
    }

    /// A button in a cell keeps its presses, as a field does.
    fn celled_at(&self, target: usize, position: Point) -> Option<Celled> {
        let hears = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.cells.is_some());
        let holder = self.nearest_under(target, hears)?;
        let pressed = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.press.is_some());
        let button = self.nearest(target, pressed).filter(|index| self.layout.is_within(*index, holder));
        if button.is_some_and(|index| index != holder && self.layout.nodes[index].cell.is_none()) {
            return None;
        }
        let headings = self.tree.headings(self.layout.nodes[holder].id);
        let is_heading =
            |node: &Node<M>| node.parent == Some(holder) && node.cell.is_some_and(|(row, _)| row < headings);
        if self.nearest(target, is_heading).is_some() {
            return None;
        }
        let Near { cell, pinned, inside } = self.cell_near(holder, position, None)?;
        Some(Celled { holder: self.layout.nodes[holder].id, cell, inside, pinned })
    }

    pub(super) fn press_cells(&mut self, target: usize, press: &Press, messages: &mut Vec<M>) -> Option<Celled> {
        let celled = self.celled_at(target, press.last)?;
        self.tell_cells(celled, press, (PointerPhase::Down, false), messages).then_some(celled)
    }

    pub(super) fn drag_cells(&mut self, press_index: usize, position: Point, messages: &mut Vec<M>) {
        self.presses[press_index].last = position;
        let Some(celled) = self.presses[press_index].celled else { return };
        let Some(holder) = self.layout.index.get(&celled.holder).copied() else { return };
        let Some(Near { cell, inside, .. }) = self.cell_near(holder, position, Some(celled.pinned)) else { return };
        let to = Celled { cell, inside, ..celled };
        self.presses[press_index].celled = Some(to);
        if cell != celled.cell {
            let celled = to;
            let press = self.presses[press_index];
            self.tell_cells(celled, &press, (PointerPhase::Move, false), messages);
        }
    }

    pub(super) fn release_cells(&mut self, press: &Press, cancelled: bool, messages: &mut Vec<M>) {
        let Some(celled) = press.celled else { return };
        let (row, column) = celled.cell;
        if self.tree.has_cell(celled.holder, (row + self.tree.headings(celled.holder), column)) {
            self.tell_cells(celled, press, (PointerPhase::Up, cancelled), messages);
            return;
        }
        let Some(holder) = self.layout.index.get(&celled.holder).copied() else { return };
        if let Some(Near { cell, .. }) = self.cell_near(holder, press.last, Some(celled.pinned)) {
            self.tell_cells(Celled { cell, inside: false, ..celled }, press, (PointerPhase::Up, cancelled), messages);
        }
    }

    pub(super) fn tap_cells(&mut self, target: usize, press: &Press, messages: &mut Vec<M>) {
        if let Some(celled) = self.press_cells(target, press, messages) {
            self.tell_cells(celled, press, (PointerPhase::Up, false), messages);
        }
    }
}
