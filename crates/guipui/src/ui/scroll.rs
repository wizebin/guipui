use std::iter::successors;

use crate::component::Action;
use crate::event::{Direction, Response, ScrollEvent};
use crate::geometry::{Axis, Point, Rect};
use crate::id::NodeId;
use crate::paint::display::{Bar, Scrollbars, pose_of, scrollbar};
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Node, ScrollInfo};
use crate::ui::wishes::Wish;
use crate::ui::{BAR_GROWTH, FOCUS_MARGIN, SCROLL_STEP, Track, Ui};

/// The most of a turn of the wheel that counts when zooming, in pixels. A trackpad gives a few of them at a time.
const NOTCH: f32 = 20.0;
const GROWS: f32 = 0.01;
const FINEST: f64 = 16384.0;

impl<M: Clone + 'static> Ui<M> {
    pub fn set_scrollbars(&mut self, scrollbars: Option<Scrollbars>) {
        self.scrollbars = scrollbars;
        self.undrawn = true;
    }

    /// The regions that are at their end and stay there.
    pub(super) fn stuck_to_end(&self) -> Vec<Track> {
        let at_end = |node: &Node<M>| {
            let info = node.scroll.filter(|_| node.sticks)?;
            let state = self.scrolls.get(&(node.id, info.axis))?;
            (state.offset >= info.max_offset() - 1.0).then_some((node.id, info.axis))
        };
        self.layout.marked(Mark::Scrolls).filter_map(|(_, node)| at_end(node)).collect()
    }

    pub(super) fn thumb_at(&self, position: Point) -> Option<(Track, f32)> {
        let style = self.scrollbars?;
        let top = self.hit(position, Node::is_there)?;
        let floats = successors(Some(top), |index| self.layout.nodes[*index].parent)
            .find(|index| self.layout.nodes[*index].floating);
        let reached = |region: usize| floats.is_none_or(|floats| region >= floats);
        self.scroll_chain(top).into_iter().filter(|(region, _)| reached(*region)).find_map(|(region, info)| {
            if self.layout.nodes[region].bare {
                return None;
            }
            let (bar, thumb) = scrollbar(&info, &Scrollbars { thickness: style.wide, ..style })?;
            let position = self.own_point(region, position);
            // A pointer pushed to the side of a window that fills the screen is past the bar.
            let axis = info.axis;
            let pushed = Point::new(position.x.min(bar.right() - 0.5), position.y.min(bar.bottom() - 0.5));
            let Rect { x, y, width, height } = info.edge;
            let position =
                if Rect::new(x, y, width + 1.0, height + 1.0).contains(position) { pushed } else { position };
            let held = if thumb.contains(position) {
                axis.of(position) - axis.start(&thumb)
            } else {
                axis.main(thumb.size()) * 0.5
            };
            bar.contains(position).then_some((self.track(region, &info), held))
        })
    }

    fn held_bar(&self, track: Track) -> bool {
        self.presses.iter().any(|press| press.thumb.is_some_and(|(held, _)| held == track))
    }

    pub(super) fn bar(&self, track: Track) -> Bar {
        let held = self.held_bar(track);
        let state = self.scrolls.get(&track).copied().unwrap_or_default();
        let shown = match self.scrollbars.and_then(|style| style.linger) {
            Some(linger) if !held && self.bar != Some(track) => state.shown(self.now, linger),
            _ => 1.0,
        };
        Bar { shown, grown: state.grown, held }
    }

    pub(super) fn hover_bar(&mut self, position: Option<Point>) {
        let bar = position.and_then(|position| self.thumb_at(position)).map(|(track, _)| track);
        if bar != self.bar {
            let left = std::mem::replace(&mut self.bar, bar);
            self.undrawn = true;
            for track in left.into_iter().chain(bar) {
                self.scrolls.entry(track).or_default().stirred = self.now;
            }
        }
    }

    pub(super) fn grow_bars(&mut self, seconds: f32) {
        let tracks: Vec<Track> = self.scrolls.keys().copied().collect();
        for track in tracks {
            let wanted = if self.bar == Some(track) || self.held_bar(track) { 1.0 } else { 0.0 };
            let Some(state) = self.scrolls.get_mut(&track) else { continue };
            if state.grown != wanted {
                let step = seconds / BAR_GROWTH;
                state.grown = state.grown + (wanted - state.grown).clamp(-step, step);
                state.stirred = self.now;
            }
        }
    }

    pub(super) fn bars_changing(&self) -> bool {
        let Some(style) = self.scrollbars else { return false };
        let shows = |track: &Track| {
            let node = self.layout.get(track.0).filter(|node| !node.bare);
            node.and_then(|node| node.track(track.1)).is_some_and(|info| info.max_offset() > 0.5)
        };
        self.scrolls.iter().any(|(track, state)| {
            let wide = self.bar == Some(*track) || self.held_bar(*track);
            let growing = state.grown != if wide { 1.0 } else { 0.0 };
            let fading = !wide && style.linger.is_some_and(|linger| state.shown(self.now, linger) > 0.0);
            (growing || fading) && shows(track)
        })
    }

    pub(super) fn drag_thumb(&mut self, track: Track, held: f32, position: Point) {
        let (id, axis) = track;
        let Some(style) = self.scrollbars else { return };
        let Some(index) = self.layout.index.get(&id).copied() else { return };
        let Some(info) = self.layout.nodes[index].track(axis) else { return };
        let position = self.own_point(index, position);
        let Some((bar, thumb)) = scrollbar(&info, &style) else { return };
        let room = axis.main(bar.size()) - axis.main(thumb.size());
        if room <= 0.0 {
            return;
        }
        let along = ((axis.of(position) - held - axis.start(&bar)) / room).clamp(0.0, 1.0);
        self.scroll_region(track, f64::from(along) * info.max_offset() - info.offset);
    }

    pub(super) fn scroll_chain(&self, index: usize) -> Vec<(usize, ScrollInfo)> {
        let tracks = |index: usize| self.layout.nodes[index].tracks().map(move |info| (index, info));
        self.outward(index).into_iter().flat_map(tracks).collect()
    }

    pub(super) fn track(&self, index: usize, info: &ScrollInfo) -> Track {
        (self.layout.nodes[index].id, info.axis)
    }

    pub(super) fn scroll_region(&mut self, track: Track, amount: f64) -> f64 {
        if amount.is_nan() {
            return 0.0;
        }
        let (id, axis) = track;
        let Some(info) = self.layout.get(id).and_then(|node| node.track(axis)) else { return amount };
        let state = self.scrolls.entry(track).or_default();
        let was = state.offset;
        let wanted = was + amount;
        let target = wanted.clamp(0.0, info.max_offset());
        // To exactly one end is a wish to be there, whatever is on the way.
        let ends = target == wanted && (target == 0.0 || target == info.max_offset());
        let uneven = self.tree.scroll_uneven(id, amount as f32, ends);
        if target != wanted && uneven {
            state.stirred = self.now;
            self.stale = true;
            self.reading_on = false;
            self.refresh();
            let left = f64::from(self.tree.left_over(id));
            return if left.abs() < 1e-3 { 0.0 } else { left };
        }
        // Else what's added up from an `f32` would leave it a hair off a whole pixel.
        let target = if ends { target } else { (target * FINEST).round() / FINEST };
        let moved = target - was;
        if moved != 0.0 {
            state.offset = target;
            state.stirred = self.now;
            self.stale = true;
            self.reading_on = false;
            self.tree.scrolled(id);
        }
        let leftover = amount - moved;
        // Float rounding leaves crumbs of leftover that would read as hitting the end.
        if leftover.abs() < 1e-3 { 0.0 } else { leftover }
    }

    pub(super) fn scroll_at(&mut self, position: Point, delta: Point, notched: bool) -> Response<M> {
        let Some(index) = self.hit(position, Node::is_there) else { return Response::ignored() };
        if self.modifiers.control && delta.y != 0.0 {
            let hears = |node: &Node<M>| {
                node.handlers.as_ref().is_some_and(|handlers| handlers.pinch.is_some() || handlers.scroll.is_some())
            };
            let nearest = self.nearest(index, hears).and_then(|index| self.layout.nodes[index].handlers.as_ref());
            if nearest.is_some_and(|handlers| handlers.pinch.is_some()) {
                return self.pinch_at(position, (-delta.y.clamp(-NOTCH, NOTCH) * GROWS).exp());
            }
        }
        // A Mac has turned it already.
        let turned = self.modifiers.shift && !self.modifiers.control && !self.modifiers.meta && delta.x == 0.0;
        let delta = if turned { Point::new(delta.y, 0.0) } else { delta };
        let around: Vec<NodeId> = self.outward(index).into_iter().map(|index| self.layout.nodes[index].id).collect();
        let mut messages = Vec::new();
        let (mut left, mut heard, mut scrolls) = (delta, delta, false);
        for id in around {
            if heard != Point::ZERO
                && let Some(action) = self.scrolled_on(id, position, heard, notched)
                && !action.is_nothing()
            {
                self.act(action, &mut messages);
                return Response { messages, consumed: true };
            }
            let tracks: Vec<ScrollInfo> = self.layout.get(id).map(|node| node.tracks().collect()).unwrap_or_default();
            for info in tracks {
                scrolls = true;
                // A notch is so many lines of it, and the rest follows a hand.
                let index = self.layout.index.get(&id).filter(|_| !notched);
                let length = index.map_or(1.0, |index| self.own_length(*index, position, info.axis));
                let along = self.scroll_region((id, info.axis), f64::from(info.axis.of(left) * length)) as f32 / length;
                // At its end it still has the wheel, or what's around it would jump as the end is reached.
                let has = info.max_offset() > 0.5;
                match info.axis {
                    Axis::Horizontal => (left.x, heard.x) = (along, if has { 0.0 } else { heard.x }),
                    Axis::Vertical => (left.y, heard.y) = (along, if has { 0.0 } else { heard.y }),
                }
            }
        }
        let blocked = self.hit(position, Node::claims_pointer).is_some();
        Response { messages, consumed: scrolls || blocked }
    }

    fn scrolled_on(&self, id: NodeId, position: Point, delta: Point, notched: bool) -> Option<Action<M>> {
        let index = self.layout.index.get(&id).copied()?;
        let node = &self.layout.nodes[index];
        let scroll = node.handlers.as_ref().filter(|_| !node.disabled)?.scroll.as_ref()?;
        let local = self.place_on(index, position);
        Some(scroll(&ScrollEvent { delta, local, size: node.rect.size(), modifiers: self.modifiers, notched }))
    }

    pub(super) fn fling(&mut self, position: Point, velocity: Point) -> Response<M> {
        let Some(index) = self.hit(position, Node::is_there) else { return Response::ignored() };
        let chain = self.scroll_chain(index);
        let along = chain.iter().find(|(_, info)| info.axis.of(velocity) != 0.0);
        if let Some((region, info)) = along {
            let speed = info.axis.of(velocity) * self.own_length(*region, position, info.axis);
            self.scrolls.entry(self.track(*region, info)).or_default().velocity = speed;
        }
        Response { messages: Vec::new(), consumed: !chain.is_empty() }
    }

    /// Whether anything is still moving from a flick.
    pub fn coasting(&self) -> bool {
        self.scrolls.values().any(|state| state.velocity != 0.0)
    }

    pub(super) fn region_of(&self, index: usize) -> Option<usize> {
        self.scroll_chain(index).into_iter().map(|(region, _)| region).find(|region| *region != index)
    }

    pub fn scrolls_along(&mut self, key: &str, axis: Axis) -> bool {
        self.refresh();
        let mut current = self.layout.nodes.iter().position(|node| node.key.as_deref() == Some(key));
        while let Some(at) = current {
            if self.layout.nodes[at].track(axis).is_some() {
                return true;
            }
            current = self.layout.nodes[at].parent;
        }
        false
    }

    pub fn scroll_focused(&mut self, amount: f32) {
        self.refresh();
        let owner = self.focused_index().and_then(|index| self.region_of(index));
        let main = |node: &Node<M>| node.scroll.map(|info| (node.id, info.axis));
        let regions: Vec<Track> = match owner {
            Some(region) => main(&self.layout.nodes[region]).into_iter().collect(),
            None => self.layout.marked(Mark::Scrolls).filter_map(|(_, node)| main(node)).collect(),
        };
        for region in regions {
            self.scroll_region(region, f64::from(amount));
        }
    }

    pub fn scroll_focused_by(&mut self, amount: Point) {
        self.refresh();
        let mut chain = self.focused_index().map(|index| self.scroll_chain(index)).unwrap_or_default();
        if chain.is_empty() {
            let nodes = self.layout.marked(Mark::Scrolls);
            chain = nodes.flat_map(|(index, node)| node.tracks().map(move |info| (index, info))).collect();
        }
        self.scroll_along(&chain, amount);
    }

    /// What the first can't take goes to the next.
    pub(super) fn scroll_along(&mut self, chain: &[(usize, ScrollInfo)], amount: Point) {
        let tracks: Vec<Track> = chain.iter().map(|(region, info)| self.track(*region, info)).collect();
        let mut left = amount;
        for track in tracks {
            let leftover = self.scroll_region(track, f64::from(track.1.of(left))) as f32;
            match track.1 {
                Axis::Horizontal => left.x = leftover,
                Axis::Vertical => left.y = leftover,
            }
        }
    }

    /// Brings a row of the list or grid with this key into view, though it only has the rows near what's showing. It
    /// moves no further than it has to. False if there's no such row yet, and then the next interface is asked for it.
    pub fn scroll_to_row(&mut self, key: &str, row: usize) -> bool {
        self.wish(Wish::Row(key.to_owned(), row))
    }

    /// The same for a cell of a grid, both ways. A row or a column that's pinned is in view already.
    pub fn scroll_to_cell(&mut self, key: &str, row: usize, column: usize) -> bool {
        self.wish(Wish::Cell(key.to_owned(), row, column))
    }

    pub(super) fn scroll_to_column_now(&mut self, key: &str, column: usize) -> bool {
        self.refresh();
        let Some(node) = self.layout.find(key) else { return false };
        let Some(span) = self.tree.column_span(node.id, column) else { return false };
        let Some((start, extent)) = span else { return true };
        let Some(info) = node.track(Axis::Horizontal) else { return true };
        let track = (node.id, Axis::Horizontal);
        let before = (start - info.offset) as f32;
        let after = before + extent - info.viewport.width;
        let shift = if before < 0.0 { before } else { after.max(0.0).min(before) };
        self.scrolls.entry(track).or_default().velocity = 0.0;
        self.scroll_region(track, f64::from(shift));
        true
    }

    pub(super) fn scroll_to_row_now(&mut self, key: &str, row: usize) -> bool {
        self.refresh();
        // How tall the rows on the way are may only be known once they're there.
        for _ in 0..16 {
            self.refresh();
            let Some(node) = self.layout.find(key) else { return false };
            let row = row.saturating_add(self.tree.headings(node.id));
            if self.tree.is_pinned(node.id, row) {
                return true;
            }
            let Some((axis, start, extent)) = self.tree.row_span(node.id, row) else { return false };
            let Some(info) = node.track(axis) else { return false };
            let node_id = node.id;
            let track = (node_id, axis);
            let length = axis.main(info.viewport.size());
            let before = (start - info.offset) as f32;
            let after = before + extent - length;
            let shift = if before < 0.0 { before } else { after.max(0.0).min(before) };
            self.scrolls.entry(track).or_default().velocity = 0.0;
            if shift.abs() < 0.01 {
                break;
            }
            if self.tree.place_row(node_id, row, if before < 0.0 { 0.0 } else { (length - extent).max(0.0) }) {
                self.stale = true;
            } else if self.scroll_region(track, f64::from(shift)) == f64::from(shift) {
                break;
            }
        }
        true
    }

    /// Scrolls the region with this key to so far from its start. It holds for the next interface too, so `update` can ask for
    /// a place that's only about to be there. False if nothing with the key scrolls yet.
    pub fn scroll_to(&mut self, key: &str, offset: f64) -> bool {
        self.wish(Wish::Offset(key.to_owned(), offset))
    }

    /// The same one way, as for scrolling a `grid` sideways.
    pub fn scroll_to_axis(&mut self, key: &str, axis: Axis, offset: f64) -> bool {
        self.wish(Wish::Along(key.to_owned(), axis, offset))
    }

    pub(super) fn scroll_to_now(&mut self, key: &str, offset: f64) -> bool {
        self.refresh();
        let axis = self.layout.find(key).and_then(|node| node.scroll).map(|info| info.axis);
        axis.is_some_and(|axis| self.scroll_to_axis_now(key, axis, offset))
    }

    pub(super) fn scroll_to_axis_now(&mut self, key: &str, axis: Axis, offset: f64) -> bool {
        self.refresh();
        let Some((id, info)) = self.layout.find(key).and_then(|node| Some((node.id, node.track(axis)?))) else {
            return false;
        };
        self.scrolls.entry((id, info.axis)).or_default().velocity = 0.0;
        self.scroll_region((id, info.axis), offset - info.offset);
        true
    }

    /// Scrolls the region with this key to its end, as for a log or a chat, even where what's there hasn't been built.
    /// It's the end of what `update` leads to. False if nothing with the key scrolls yet.
    pub fn scroll_to_end(&mut self, key: &str) -> bool {
        self.wish(Wish::End(key.to_owned()))
    }

    pub fn scroll_to_start(&mut self, key: &str) -> bool {
        self.wish(Wish::Start(key.to_owned()))
    }

    pub(super) fn scroll_all(&mut self, key: &str, way: f64) -> bool {
        // What's built on the way can turn out longer than it was thought to be.
        for _ in 0..16 {
            self.refresh();
            let Some(node) = self.layout.find(key) else { return false };
            let Some(info) = node.scroll else { return false };
            let track = (node.id, info.axis);
            let left = if way > 0.0 { info.max_offset() - info.offset } else { info.offset };
            self.scrolls.entry(track).or_default().velocity = 0.0;
            if left < 0.5 {
                break;
            }
            self.scroll_region(track, left * way);
        }
        true
    }

    pub(super) fn fits_in_view(&self, id: NodeId) -> bool {
        let Some(node) = self.layout.get(id) else { return true };
        let holders = successors(node.parent, |at| self.layout.nodes[*at].parent);
        holders
            .flat_map(|at| self.layout.nodes[at].tracks())
            .all(|info| info.axis.main(node.rect.size()) <= info.axis.main(info.viewport.size()))
    }

    pub fn scroll_into_view(&mut self, id: NodeId) {
        self.reveal(id, |ui, index| ui.layout.nodes[index].rect);
    }

    pub(super) fn reveal(&mut self, id: NodeId, part: impl Fn(&Ui<M>, usize) -> Rect) {
        for _ in 0..16 {
            self.refresh();
            let Some(index) = self.layout.index.get(&id).copied() else { return };
            let rect = part(self, index);
            let mut shifts = Vec::new();
            let mut rect = rect;
            let mut inside = &self.layout.nodes[index];
            while let Some(at) = inside.parent.filter(|_| !inside.gist.has(Mark::Panel)) {
                // One on its way somewhere is as good as at its laid out place, where most come to rest.
                let rested =
                    self.with_interaction(|interaction| pose_of(inside, interaction)).filter(|pose| pose.settled);
                rect = rested.and_then(|pose| pose.transform.projection(&inside.rect).bounds(&rect)).unwrap_or(rect);

                let node = &self.layout.nodes[at];
                for info in node.tracks() {
                    let pinned = match info.axis {
                        Axis::Horizontal => inside.pinned_x,
                        Axis::Vertical => inside.pinned_y,
                    };
                    let shift = reveal_shift(info.axis, &info.viewport, &rect);
                    if shift != 0.0 && !pinned {
                        shifts.push(((node.id, info.axis), shift));
                    }
                }
                inside = node;
            }
            let moved = shifts.into_iter().any(|(region, shift)| {
                self.scrolls.entry(region).or_default().velocity = 0.0;
                self.scroll_region(region, f64::from(shift)) != f64::from(shift) && shift.abs() >= 1e-3
            });
            if !moved {
                return;
            }
        }
    }
}

pub(super) fn scroll_step(info: &ScrollInfo, direction: Direction) -> Option<f64> {
    let step = f64::from(info.axis.main(info.viewport.size()) * SCROLL_STEP);
    let along = matches!(
        (info.axis, direction),
        (Axis::Vertical, Direction::Up | Direction::Down) | (Axis::Horizontal, Direction::Left | Direction::Right)
    );
    let forward = matches!(direction, Direction::Down | Direction::Right);
    match (along, forward) {
        (true, true) if info.offset < info.max_offset() - 0.5 => Some(step.min(info.max_offset() - info.offset)),
        (true, false) if info.offset > 0.5 => Some(-step.min(info.offset)),
        _ => None,
    }
}

fn reveal_shift(axis: Axis, viewport: &Rect, rect: &Rect) -> f32 {
    let (start, end) = (axis.start(viewport), axis.end(viewport));
    let (node_start, node_end) = (axis.start(rect), axis.end(rect));
    let margin = FOCUS_MARGIN.min(((end - start) - (node_end - node_start)).max(0.0) * 0.5);
    if node_start <= start && node_end >= end {
        0.0
    } else if node_start < start + margin {
        node_start - start - margin
    } else if node_end > end - margin {
        (node_end - end + margin).min(node_start - start - margin)
    } else {
        0.0
    }
}
