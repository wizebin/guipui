//! Places in the window and in what moves, turns or is sized within it. What's laid out has its own measure, and a pointer has
//! the window's.

use std::iter::successors;

use crate::geometry::{Axis, Point, Rect};
use crate::id::NodeId;
use crate::paint::display::{Moved, transforms};
use crate::paint::projection::Projection;
use crate::ui::layout::marks::Mark;
use crate::ui::{Press, Ui};

/// How far to look along something for how large it's shown there.
const NEARBY: f32 = 1.0;

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn moved(&self) -> Option<Moved<'_, M>> {
        self.with_interaction(|interaction| transforms(&self.layout, interaction))
    }

    /// Where a point of the window is in what an element is laid out in. None past the horizon of something tilted.
    pub(super) fn local_point(&self, index: usize, point: Point) -> Option<Point> {
        match self.moved() {
            None => Some(point),
            Some(moved) => moved[index].inverse().and_then(|inverse| inverse.apply(point)),
        }
    }

    /// The same for something that's known to be there.
    pub(super) fn own_point(&self, index: usize, point: Point) -> Point {
        self.local_point(index, point).unwrap_or(point)
    }

    /// Where a point of the window is from the corner of an element, as it's laid out.
    pub(super) fn place_on(&self, index: usize, at: Point) -> Point {
        let rect = self.layout.nodes[index].rect;
        self.own_point(index, at) - Point::new(rect.x, rect.y)
    }

    /// How far something went, by the measure of an element or else the window's. Nowhere if either end is past its horizon.
    pub(super) fn own_way(&self, index: Option<usize>, from: Point, to: Point) -> Point {
        let Some(index) = index else { return to - from };
        let ends = self.local_point(index, from).zip(self.local_point(index, to));
        ends.map_or(Point::ZERO, |(from, to)| to - from)
    }

    /// How many of an element's units are as long as one of the window's, along one way of its own.
    pub(super) fn own_length(&self, index: usize, at: Point, axis: Axis) -> f32 {
        let Some(moved) = self.moved() else { return 1.0 };
        let shown = |local: Point| moved[index].apply(local);
        let steps = self.local_point(index, at).and_then(|at| Some((shown(at)?, shown(at + axis.point(NEARBY, 0.0))?)));
        steps.map(|(from, to)| NEARBY / (to - from).length()).filter(|length| length.is_finite()).unwrap_or(1.0)
    }

    /// What's around each element, out from this one. Around a panel is what it's seen in, or else where it was written.
    pub(super) fn outward(&self, index: usize) -> Vec<usize> {
        let moved = self.layout.has(Mark::Panel).then(|| self.moved()).flatten();
        let around = |index: &usize| {
            let node = &self.layout.nodes[*index];
            let seen = moved.as_ref().filter(|_| node.gist.has(Mark::Panel)).and_then(|moved| moved.seen_in(*index));
            seen.or(node.parent)
        };
        // One panel may be written in what another shows.
        let mut all: Vec<usize> = Vec::new();
        for index in successors(Some(index), around) {
            if all.contains(&index) {
                break;
            }
            all.push(index);
        }
        all
    }

    /// Where a point of the window is on the panel an element is on, or there if it's on none.
    pub(super) fn beside(&self, index: usize, point: Point) -> Point {
        let Some(panel) = self.layout.panel_of(index) else { return point };
        let back = self.moved().and_then(|moved| moved.out_of_panel(Some(panel)).inverse());
        back.and_then(|back| back.apply(point)).unwrap_or(point)
    }

    /// All of the window, or of a panel.
    pub(super) fn surface(&self, panel: Option<usize>) -> Rect {
        let on = panel.and_then(|panel| self.layout.nodes[panel].panel.as_ref());
        on.map_or(Rect::new(0.0, 0.0, self.size().width, self.size().height), |mounted| mounted.on.room())
    }

    /// As `shown_at`, but on the panel it's on if there is one, wherever that is.
    pub(super) fn part_inside(&self, index: usize, part: Rect) -> Rect {
        self.moved().map_or(Some(part), |moved| moved.inside(index).bounds(&part)).unwrap_or(Rect::ZERO)
    }

    /// As `shown_rect`, but on the panel it's on.
    pub(super) fn shown_inside(&self, index: usize) -> Rect {
        match self.moved() {
            None => self.layout.nodes[index].visible_rect(),
            Some(moved) => self.uncut(index, |index| moved.inside(index)),
        }
    }

    /// Where a part of an element shows in the window.
    pub(super) fn shown_at(&self, index: usize, part: Rect) -> Rect {
        self.moved().map_or(Some(part), |moved| moved[index].bounds(&part)).unwrap_or(Rect::ZERO)
    }

    /// Where an element shows in the window, without what's cut away.
    pub(super) fn shown_rect(&self, index: usize) -> Rect {
        self.shown_part(self.moved().as_ref(), index)
    }

    /// The part of a node that isn't cut away, where it shows.
    pub(super) fn shown_part(&self, moved: Option<&Moved<M>>, index: usize) -> Rect {
        match moved {
            None => self.layout.nodes[index].visible_rect(),
            Some(moved) => self.uncut(index, |index| &moved[index]),
        }
    }

    fn uncut<'moved>(&self, index: usize, moved: impl Fn(usize) -> &'moved Projection) -> Rect {
        let nodes = &self.layout.nodes;
        let above = |index: usize| nodes[index].drawn_in();
        let placed = |index: Option<usize>, part: Rect| {
            index.map_or(Some(part), |index| moved(index).bounds(&part)).unwrap_or(Rect::ZERO)
        };
        let mut part = placed(Some(index), nodes[index].rect.intersect(&nodes[index].own_clip()));
        for turned in successors(Some(index), |index| above(*index)).filter(|index| nodes[*index].moves()) {
            part = part.intersect(&placed(above(turned), nodes[turned].cut_around()));
        }
        part
    }

    /// Whether a point of the window is one of what a press is measured by, and not past the horizon of that. A swipe goes by
    /// what's around it, and a press that nothing has taken yet by the window.
    pub(super) fn reaches(&self, press: &Press, point: Point) -> bool {
        let index = |id: NodeId| self.layout.index.get(&id).copied();
        let scrolls = press.thumb.map(|(track, _)| track).or(press.dragging).map(|(id, _)| id);
        let measured = match (scrolls, press.swiping) {
            (Some(id), _) => index(id),
            (None, Some(swiping)) => index(swiping.id).and_then(|index| self.layout.nodes[index].drawn_in()),
            (None, None) => press.target.filter(|_| press.captured || press.selecting).and_then(index),
        };
        measured.is_none_or(|index| self.local_point(index, point).is_some())
    }
}
