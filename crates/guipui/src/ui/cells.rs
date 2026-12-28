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
    /// Whether it began in what stays put, down and across.
    pinned: [bool; 2],
}

impl<M: Clone> Ui<M> {
    /// The cell nearest to somewhere. One that stays put is only taken where the rest are at their start, or the press
    /// began in one, as it's in the way of what's scrolled under it.
    fn cell_near(
        &self,
        holder: usize,
        position: Point,
        began: Option<[bool; 2]>,
    ) -> Option<((usize, usize), [bool; 2])> {
        let nodes = &self.layout.nodes;
        let at = self.local_point(holder, position).unwrap_or(position);
        let scrolled = |axis: Axis| nodes[holder].track(axis).is_some_and(|info| info.offset > 0.5);
        let barred = [Axis::Vertical, Axis::Horizontal].map(scrolled);
        let taken = |node: &&Node<M>| {
            let pinned = [node.pinned_y, node.pinned_x];
            began.is_none_or(|began| (0..2).all(|side| !pinned[side] || began[side] || !barred[side]))
        };
        let apart = |at: f32, start: f32, end: f32| (start - at).max(at - end).max(0.0);
        let away = |node: &Node<M>| {
            let rect = node.visible_rect();
            (apart(at.y, rect.y, rect.bottom()), apart(at.x, rect.x, rect.right()))
        };
        let cells = nodes[holder + 1..].iter().take_while(|node| node.parent.is_some_and(|parent| parent >= holder));
        let cells = cells.filter(|node| node.parent == Some(holder) && node.is_visible() && node.cell.is_some());
        let near = cells.filter(taken).map(|node| (away(node), node)).min_by(|(one, first), (other, second)| {
            let drawn_over = (second.pinned_x, second.pinned_y).cmp(&(first.pinned_x, first.pinned_y));
            one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1)).then(drawn_over)
        });
        near.and_then(|(_, node)| Some((node.cell?, [node.pinned_y, node.pinned_x])))
    }

    fn tell_cells(&mut self, celled: Celled, press: &Press, phase: PointerPhase, messages: &mut Vec<M>) -> bool {
        let node = self.layout.get(celled.holder).filter(|node| !node.disabled);
        let Some(told) = node.and_then(|node| node.handlers.as_ref()?.cells.clone()) else { return false };
        let (row, column) = celled.cell;
        let action = told(&CellEvent { phase, row, column, clicks: press.clicks, modifiers: self.modifiers });
        let heard = !matches!(action, crate::component::Action::Nothing);
        self.act(action, messages);
        heard
    }

    fn celled_at(&self, target: usize, position: Point) -> Option<Celled> {
        let hears = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.cells.is_some());
        let holder = self.nearest(target, hears)?;
        let (cell, pinned) = self.cell_near(holder, position, None)?;
        Some(Celled { holder: self.layout.nodes[holder].id, cell, pinned })
    }

    pub(super) fn press_cells(&mut self, target: usize, press: &Press, messages: &mut Vec<M>) -> Option<Celled> {
        let celled = self.celled_at(target, press.last)?;
        self.tell_cells(celled, press, PointerPhase::Down, messages).then_some(celled)
    }

    pub(super) fn drag_cells(&mut self, press_index: usize, position: Point, messages: &mut Vec<M>) {
        self.presses[press_index].last = position;
        let Some(celled) = self.presses[press_index].celled else { return };
        let Some(holder) = self.layout.index.get(&celled.holder).copied() else { return };
        let Some((cell, _)) = self.cell_near(holder, position, Some(celled.pinned)) else { return };
        if cell != celled.cell {
            let celled = Celled { cell, ..celled };
            self.presses[press_index].celled = Some(celled);
            let press = self.presses[press_index];
            self.tell_cells(celled, &press, PointerPhase::Move, messages);
        }
    }

    pub(super) fn release_cells(&mut self, press: &Press, messages: &mut Vec<M>) {
        if let Some(celled) = press.celled {
            self.tell_cells(celled, press, PointerPhase::Up, messages);
        }
    }

    pub(super) fn tap_cells(&mut self, target: usize, press: &Press, messages: &mut Vec<M>) {
        if let Some(celled) = self.press_cells(target, press, messages) {
            self.tell_cells(celled, press, PointerPhase::Up, messages);
        }
    }
}
