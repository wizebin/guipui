//! Places in the window and in what moves, turns or is sized within it. What's laid out has its own measure, and a pointer has
//! the window's.

use std::iter::successors;

use crate::geometry::{Axis, Point, Rect};
use crate::id::NodeId;
use crate::paint::display::{Moved, transforms};
use crate::ui::layout::marks::Mark;
use crate::ui::{Press, Ui};

/// How far to look along something for how large it's shown there.
const NEARBY: f32 = 1.0;

/// The least of all the ways to the same place, round something whose sides meet.
fn short_way(way: f32, round: f32) -> f32 {
    if round > 0.0 { way - (way / round).round() * round } else { way }
}

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn moved(&self) -> Option<Moved<'_, M>> {
        self.with_interaction(|interaction| transforms(&self.layout, interaction))
    }

    /// Where a point of the window is in what an element is laid out in, for one that's known to be there or a drag that began
    /// on it. It goes on past the edge of something bent, and is None past the horizon of something tilted.
    pub(super) fn local_point(&self, index: usize, point: Point) -> Option<Point> {
        let Some(moved) = self.moved() else { return Some(point) };
        moved.inside(index).inverse()?.apply(self.surface_point(&moved, index, point)?)
    }

    /// The same on the panel it's on. Where the sides of that meet, it's the nearest to the element of all that are there.
    fn surface_point(&self, moved: &Moved<M>, index: usize, point: Point) -> Option<Point> {
        let panel = self.layout.panel_of(index);
        let at = moved.toward(panel, point)?;
        let rounds = moved.rounds(panel);
        if rounds == Point::ZERO {
            return Some(at);
        }
        let rect = moved.inside(index).bounds(&self.layout.nodes[index].rect)?;
        let side = |at: f32, start: f32, end: f32, round: f32| {
            let away = |at: &f32| (start - at).max(at - end).max(0.0);
            let all = [at, at - round, at + round];
            all.into_iter().min_by(|one, other| away(one).total_cmp(&away(other))).unwrap_or(at)
        };
        Some(Point::new(side(at.x, rect.x, rect.right(), rounds.x), side(at.y, rect.y, rect.bottom(), rounds.y)))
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

    /// How far something went, by the measure of an element or else the window's, and the short way where sides meet.
    /// Nowhere if either end is past its horizon.
    pub(super) fn own_way(&self, index: Option<usize>, from: Point, to: Point) -> Point {
        let (Some(index), Some(moved)) = (index, self.moved()) else { return to - from };
        let way = || {
            let (from, to) = (self.surface_point(&moved, index, from)?, self.surface_point(&moved, index, to)?);
            let rounds = moved.rounds(self.layout.panel_of(index));
            let to = from + Point::new(short_way(to.x - from.x, rounds.x), short_way(to.y - from.y, rounds.y));
            let back = moved.inside(index).inverse()?;
            Some(back.apply(to)? - back.apply(from)?)
        };
        way().unwrap_or(Point::ZERO)
    }

    /// The short way from one place on the panel an element is on to another, where its sides meet.
    pub(super) fn short_way_beside(&self, index: usize, way: Point) -> Point {
        let rounds = self.moved().map_or(Point::ZERO, |moved| moved.rounds(self.layout.panel_of(index)));
        Point::new(short_way(way.x, rounds.x), short_way(way.y, rounds.y))
    }

    /// How far round it is to the same place again, along an axis of the panel an element is on. 0 where the sides don't meet.
    pub(super) fn round(&self, index: usize, axis: Axis) -> f32 {
        self.moved().map_or(0.0, |moved| axis.of(moved.rounds(self.layout.panel_of(index))))
    }

    /// How many of an element's units are as long as one of the window's, along one way of its own. On something bent, it's as
    /// most of that is.
    pub(super) fn own_length(&self, index: usize, at: Point, axis: Axis) -> f32 {
        let Some(moved) = self.moved() else { return 1.0 };
        let Some(way) = moved.way(self.layout.panel_of(index)) else { return 1.0 };
        let length = match way.flat() {
            Some(flat) => {
                let whole = moved.inside(index).then(flat);
                let steps = self.local_point(index, at);
                steps.and_then(|at| Some((whole.apply(at)?, whole.apply(at + axis.point(NEARBY, 0.0))?)))
            }
            None => {
                let inside = moved.inside(index);
                let steps = inside.apply(Point::ZERO).zip(inside.apply(axis.point(NEARBY, 0.0)));
                let [across, down] = way.lengths(moved.middle_of(self.layout.panel_of(index)));
                let sized = |at: Point| Point::new(at.x * across, at.y * down);
                steps.map(|(from, to)| (sized(from), sized(to)))
            }
        };
        let length = length.map(|(from, to)| NEARBY / (to - from).length());
        length.filter(|length| length.is_finite()).unwrap_or(1.0)
    }

    /// As far as something went, or as far as it would have in the middle of what's bent if that's less, for how fast it's
    /// going. Near the edge of a ball, a small way is a long one.
    pub(super) fn steadied(&self, index: usize, went: f32, [from, to]: [Point; 2], axis: Axis) -> f32 {
        let bent =
            |panel| self.moved().and_then(|moved| moved.way(Some(panel))).is_some_and(|way| way.flat().is_none());
        if !self.layout.panel_of(index).is_some_and(bent) {
            return went;
        }
        let most = (to - from).length() * self.own_length(index, to, axis);
        went.clamp(-most, most)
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
        let panel = self.layout.panel_of(index);
        self.moved().and_then(|moved| moved.toward(panel, point)).unwrap_or(point)
    }

    /// The same for what may not be there.
    pub(super) fn surface_at(&self, index: usize, point: Point) -> Option<Point> {
        self.moved().map_or(Some(point), |moved| moved.onto(self.layout.panel_of(index), point))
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
            Some(moved) => self.uncut(index, |index, part| moved.inside(index).bounds(part)),
        }
    }

    /// Where a part of an element shows in the window.
    pub(super) fn shown_at(&self, index: usize, part: Rect) -> Rect {
        self.moved().map_or(Some(part), |moved| moved.shown(index, &part)).unwrap_or(Rect::ZERO)
    }

    /// Whether an element shows at a point of the window, but for what else is over it.
    pub(super) fn is_seen_at(&self, moved: &Moved<M>, index: usize, point: Point) -> bool {
        let Some(panel) = self.layout.panel_of(index) else { return self.shows_at(moved, index, point) };
        let Some(picture) = moved.seen_in(panel).filter(|picture| self.is_seen_at(moved, *picture, point)) else {
            return false;
        };
        let beside = moved.onto(self.layout.panel_of(picture), point);
        let on = beside.and_then(|at| moved.panels_at(picture, at).into_iter().find(|(there, _)| *there == panel));
        on.is_some_and(|(_, at)| self.shows_at(moved, index, at))
    }

    /// Where an element shows in the window, without what's cut away.
    pub(super) fn shown_rect(&self, index: usize) -> Rect {
        self.shown_part(self.moved().as_ref(), index)
    }

    /// The part of a node that isn't cut away, where it shows.
    pub(super) fn shown_part(&self, moved: Option<&Moved<M>>, index: usize) -> Rect {
        match moved {
            None => self.layout.nodes[index].visible_rect(),
            Some(moved) => match moved.way(self.layout.panel_of(index)) {
                Some(way) if way.flat().is_none() => way.out(&self.shown_inside(index)).unwrap_or(Rect::ZERO),
                _ => self.uncut(index, |index, part| moved.shown(index, part)),
            },
        }
    }

    fn uncut(&self, index: usize, shown: impl Fn(usize, &Rect) -> Option<Rect>) -> Rect {
        let nodes = &self.layout.nodes;
        let above = |index: usize| nodes[index].drawn_in();
        let placed = |index: Option<usize>, part: Rect| {
            index.map_or(Some(part), |index| shown(index, &part)).unwrap_or(Rect::ZERO)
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
