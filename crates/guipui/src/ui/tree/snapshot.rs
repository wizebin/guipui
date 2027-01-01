use std::iter::successors;

use crate::element::Kind;
use crate::geometry::{Point, Rect, Size};
use crate::id::NodeId;
use crate::paint::Color;
use crate::style::Anchor;
use crate::ui::layout::marks::{Mark, Spot};
use crate::ui::layout::{Layout, ScrollInfo};
use crate::ui::tree::compare::builds_children;
use crate::ui::tree::sizing::snapped;
use crate::ui::tree::{Floating, Geometry, Offsets, Taken, Tree};

/// Where something shows, as what it's in comes to rest. What floats is beside that.
fn shown<M>(layout: &Layout<M>, index: usize) -> Rect {
    let around = successors(Some(index), |index| layout.nodes[*index].drawn_in());
    around.fold(layout.nodes[index].rect, |shown, index| {
        let node = &layout.nodes[index];
        let moved = node.transform.as_ref().and_then(|transform| transform.projection(&node.rect).bounds(&shown));
        moved.unwrap_or(shown)
    })
}

impl<M: Clone + 'static> Tree<M> {
    pub(crate) fn snapshot(
        &self,
        window: Size,
        [room, clear]: [Rect; 2],
        offsets: Offsets,
        snap: Option<f32>,
        layout: &mut Layout<M>,
        // Whose text a menu is open on.
        over_for: Option<NodeId>,
    ) {
        layout.begin();
        let bounds = Rect::new(0.0, 0.0, window.width, window.height);
        let mut taken = Taken { offsets, snap, layout, floats: Vec::new(), panels: Vec::new() };
        let over_on = self.over.and(over_for).and_then(|id| self.panel_around(id));
        if let Some(root) = self.root {
            self.emit(root, None, None, 0, Point::new(room.x, room.y), [bounds; 2], &mut taken);
        }
        self.emit_floats(bounds, [room, clear], None, &mut taken);
        if let Some(over) = self.over.filter(|_| over_on.is_none()) {
            taken.floats = vec![Floating { index: over, parent: None, against: room }];
            self.emit_floats(bounds, [room, clear], None, &mut taken);
        }
        let mut next = 0;
        while let Some((Floating { index, parent, .. }, written)) = taken.panels.get(next).copied() {
            next += 1;
            let Some(mounted) = &self.at(index).props.panel else { continue };
            let room = mounted.on.room();
            (taken.snap, taken.floats) = (Some(mounted.on.scale()), Vec::new());
            let at = taken.layout.count();
            self.emit(index, parent, None, 0, Point::ZERO, [room; 2], &mut taken);
            taken.layout.float(at, None);
            taken.layout.found.written.push((at, written));
            if let Some(over) = self.over.filter(|_| over_on == Some(index)) {
                taken.floats.push(Floating { index: over, parent: None, against: room });
            }
            self.emit_floats(room, [room; 2], Some(at), &mut taken);
        }
        layout.finish();
    }

    /// As it was laid out, whatever it's rounded to where it is.
    pub(crate) fn size_of(&self, id: NodeId) -> Option<Size> {
        self.index.get(&id).map(|index| self.at(*index).size)
    }

    pub(crate) fn holds(&self, id: NodeId) -> bool {
        self.index.contains_key(&id)
    }

    /// It's put over the rest of what it's in, wherever that leaves it.
    #[cfg(feature = "testing")]
    pub(crate) fn is_laid_over(&self, id: NodeId) -> bool {
        self.index.get(&id).is_some_and(|index| self.at(*index).style.absolute)
    }

    fn panel_around(&self, id: NodeId) -> Option<usize> {
        let around = successors(self.index.get(&id).copied(), |index| self.at(*index).parent);
        around.into_iter().find(|index| self.at(*index).gist.has(Mark::Panel))
    }

    fn emit_floats(&self, bounds: Rect, [room, clear]: [Rect; 2], on: Option<usize>, taken: &mut Taken<M>) {
        let mut next = 0;
        while let Some(Floating { index, parent, against }) = taken.floats.get(next).copied() {
            next += 1;
            let node = self.at(index);
            let Some(float) = node.style.float else { continue };
            let within = if float.anchor == Anchor::Screen { room } else { clear };
            let corner = float.place(&against, node.size, &within);
            let at = taken.layout.count();
            self.emit(index, parent, None, 0, corner, [bounds; 2], taken);
            taken.layout.float(at, on);
        }
    }

    pub(super) fn cell_of(&self, index: usize, place: usize) -> Option<(usize, usize)> {
        let node = self.at(index);
        match &node.kind {
            Kind::List { .. } => {
                let (first, last) = node.rows;
                let apart = || node.cells.first().copied();
                if place < last - first { Some((first + place, 0)) } else { apart() }
            }
            Kind::Grid { .. } => node.cells.get(place).copied(),
            _ => None,
        }
    }

    #[expect(clippy::too_many_arguments, reason = "each is one thing about where it is")]
    fn emit(
        &self,
        index: usize,
        parent: Option<usize>,
        cell: Option<(usize, usize)>,
        place: usize,
        origin: Point,
        [clip, within]: [Rect; 2],
        taken: &mut Taken<M>,
    ) {
        let node = self.at(index);
        let corner = origin + node.offset;
        let rect = Rect::new(corner.x, corner.y, node.size.width, node.size.height);
        let rect = taken.snap.map_or(rect, |scale| snapped(rect, scale));
        if node.gist.placed_in {
            node.props.place.iter().for_each(|told| told.set(rect, node.size));
        }
        let track = |geometry: Geometry| {
            let Geometry { axis, viewport, edge, content, .. } = geometry;
            let furthest = (content - f64::from(axis.main(viewport.size()))).max(0.0);
            let offset = node.offset_on(axis, taken.offsets).clamp(0.0, furthest);
            ScrollInfo { axis, viewport: viewport.translate(corner), edge: edge.translate(corner), content, offset }
        };
        let (scroll, across) = (node.scroll.map(track), node.across.map(track));
        let at = taken.layout.count();
        let within_disabled = parent.is_some_and(|parent| taken.layout.nodes[parent].disabled);
        let disabled = node.gist.disables;
        let around = parent.map_or(Color::WHITE, |parent| taken.layout.nodes[parent].ink);
        let ink = node.gist.color.unwrap_or(around);
        let spot = Spot {
            id: node.id,
            parent,
            rect,
            clip,
            within,
            scroll,
            across,
            pinned: node.pinned,
            disabled: within_disabled || disabled,
            dims: disabled && !within_disabled,
            extent: match &node.kind {
                Kind::List { count, .. } => Some((*count, 1)),
                Kind::Grid { rows, columns, .. } => Some((rows.count(), columns.count())),
                _ => None,
            },
            cell,
            place_among: cell.unwrap_or((place, 0)),
            ink,
        };
        let put = taken.layout.put(spot, &node.props, node.handlers.as_ref(), node.gist);
        let snap = |piece: Rect| taken.snap.map_or(piece, |scale| snapped(piece, scale));
        put.pieces.clear();
        put.pieces.extend(node.pieces.iter().map(|piece| snap(piece.translate(origin))));
        put.called.clear();
        put.called.extend(node.instances.iter().filter_map(|instance| instance.key.clone()));
        let (own, cut) = (put.own_clip(), put.child_clip());
        let child_clips = [clip, own].map(|clip| cut.map_or(clip, |cut| clip.intersect(&cut)));
        let mut moved = Point::ZERO;
        for (info, geometry) in scroll.into_iter().zip(node.scroll).chain(across.into_iter().zip(node.across)) {
            moved += info.axis.point((info.offset - geometry.base) as f32, 0.0);
        }
        let strips = matches!(node.kind, Kind::Grid { .. }).then_some(scroll).flatten();
        let builds = builds_children(&node.kind);
        for (place, child) in node.children.iter().enumerate() {
            let below = self.at(*child);
            if !below.placed || matches!(below.kind, Kind::Hole) {
                continue;
            }
            if below.gist.has(Mark::Panel) {
                let written = taken.layout.count();
                taken.panels.push((Floating { index: *child, parent: Some(at), against: rect }, written));
                continue;
            }
            if below.style.float.is_some() {
                taken.floats.push(Floating { index: *child, parent: Some(at), against: shown(taken.layout, at) });
                continue;
            }
            let (stays_x, stays_y) = below.pinned;
            if let Some(info) = scroll.filter(|_| node.props.culls && !stays_x && !stays_y) {
                let axis = info.axis;
                let start = axis.of(corner) + axis.of(below.offset) - axis.of(moved);
                let (near, far) = (axis.start(&info.viewport), axis.end(&info.viewport));
                let margin = far - near;
                if start + axis.main(below.size) < near - margin || start > far + margin {
                    continue;
                }
            }
            let origin = Point::new(
                corner.x - if stays_x { 0.0 } else { moved.x },
                corner.y - if stays_y { 0.0 } else { moved.y },
            );
            let clips = match strips {
                Some(ScrollInfo { viewport, edge, .. }) => {
                    let (left, right) = if stays_x { (edge.x, viewport.x) } else { (viewport.x, viewport.right()) };
                    let (top, bottom) = if stays_y { (edge.y, viewport.y) } else { (viewport.y, viewport.bottom()) };
                    let strip = Rect::new(left, top, right - left, bottom - top);
                    child_clips.map(|clip| clip.intersect(&strip))
                }
                None => child_clips,
            };
            let cell = if builds { self.cell_of(index, place) } else { None };
            self.emit(*child, Some(at), cell, place, origin, clips, taken);
        }
    }
}
