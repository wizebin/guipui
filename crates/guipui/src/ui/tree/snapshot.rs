use crate::element::Kind;
use crate::geometry::{Point, Rect, Size};
use crate::id::{IdMap, NodeId};
use crate::paint::Color;
use crate::style::Anchor;
use crate::ui::layout::{Layout, Node, ScrollInfo};
use crate::ui::tree::compare::builds_children;
use crate::ui::tree::sizing::snapped;
use crate::ui::tree::{Floating, Geometry, Offsets, Taken, Tree};

impl<M: Clone> Tree<M> {
    pub(crate) fn snapshot(
        &self,
        window: Size,
        [room, clear]: [Rect; 2],
        offsets: Offsets,
        snap: Option<f32>,
    ) -> Layout<M> {
        let bounds = Rect::new(0.0, 0.0, window.width, window.height);
        let mut taken = Taken { offsets, snap, nodes: Vec::with_capacity(self.index.len()), floats: Vec::new() };
        if let Some(root) = self.root {
            self.emit(root, None, None, 0, Point::new(room.x, room.y), [bounds; 2], &mut taken);
        }
        self.emit_floats(bounds, [room, clear], &mut taken);
        if let Some(over) = self.over {
            taken.floats = vec![Floating { index: over, parent: None, against: room }];
            self.emit_floats(bounds, [room, clear], &mut taken);
        }
        let nodes = taken.nodes;
        let mut index = IdMap::default();
        index.reserve(nodes.len());
        index.extend(nodes.iter().enumerate().map(|(index, node)| (node.id, index)));
        Layout { nodes, index }
    }

    /// As it was laid out, whatever it's rounded to where it is.
    pub(crate) fn size_of(&self, id: NodeId) -> Option<Size> {
        self.index.get(&id).map(|index| self.at(*index).size)
    }

    pub(crate) fn holds(&self, id: NodeId) -> bool {
        self.index.contains_key(&id)
    }

    fn emit_floats(&self, bounds: Rect, [room, clear]: [Rect; 2], taken: &mut Taken<M>) {
        let mut next = 0;
        while let Some(Floating { index, parent, against }) = taken.floats.get(next).copied() {
            next += 1;
            let node = self.at(index);
            let Some(float) = node.style.float else { continue };
            let within = if float.anchor == Anchor::Screen { room } else { clear };
            let corner = float.place(&against, node.size, &within);
            let at = taken.nodes.len();
            self.emit(index, parent, None, 0, corner, [bounds; 2], taken);
            taken.nodes[at].floating = true;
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
        if let Some(told) = &node.props.place {
            told.set(rect);
        }
        let track = |geometry: Geometry| {
            let Geometry { axis, viewport, edge, content, .. } = geometry;
            let furthest = (content - f64::from(axis.main(viewport.size()))).max(0.0);
            let offset = node.offset_on(axis, taken.offsets).clamp(0.0, furthest);
            ScrollInfo { axis, viewport: viewport.translate(corner), edge: edge.translate(corner), content, offset }
        };
        let (scroll, across) = (node.scroll.map(track), node.across.map(track));
        let at = taken.nodes.len();
        let (pinned_x, pinned_y) = node.pinned;
        let within_disabled = parent.is_some_and(|parent| taken.nodes[parent].disabled);
        let disabled = node.props.semantics.as_ref().is_some_and(|semantics| semantics.disabled);
        let around = parent.map_or(Color::WHITE, |parent| taken.nodes[parent].ink);
        let ink = node.props.paint.color.unwrap_or(around);
        taken.nodes.push(Node {
            id: node.id,
            parent,
            rect,
            clip,
            within,
            scroll,
            across,
            pinned_x,
            pinned_y,
            floating: false,
            disabled: within_disabled || disabled,
            dims: disabled && !within_disabled,
            extent: match &node.kind {
                Kind::List { count, .. } => Some((*count, 1)),
                Kind::Grid { rows, columns, .. } => Some((rows.count(), columns.count())),
                _ => None,
            },
            cell,
            place_among: cell.unwrap_or((place, 0)),
            pieces: node
                .pieces
                .iter()
                .map(|piece| {
                    let piece = piece.translate(origin);
                    taken.snap.map_or(piece, |scale| snapped(piece, scale))
                })
                .collect(),
            props: node.props.clone(),
            ink,
            called: node.instances.iter().filter_map(|instance| instance.key.clone()).collect(),
        });
        let (own, cut) = (taken.nodes[at].own_clip(), taken.nodes[at].child_clip());
        let child_clips = [clip, own].map(|clip| cut.map_or(clip, |cut| clip.intersect(&cut)));
        let mut moved = Point::ZERO;
        for (info, geometry) in scroll.into_iter().zip(node.scroll).chain(across.into_iter().zip(node.across)) {
            moved = moved + info.axis.point((info.offset - geometry.base) as f32, 0.0);
        }
        let strips = matches!(node.kind, Kind::Grid { .. }).then_some(scroll).flatten();
        let builds = builds_children(&node.kind);
        for (place, child) in node.children.iter().enumerate() {
            let below = self.at(*child);
            if !below.placed || matches!(below.kind, Kind::Hole) {
                continue;
            }
            if below.style.float.is_some() {
                taken.floats.push(Floating { index: *child, parent: Some(at), against: rect });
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
