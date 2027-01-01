//! Pictures on what isn't flat, and the way from a panel out to the window.

use std::any::Any;
use std::sync::Arc;

use crate::geometry::{Point, Rect};
use crate::paint::picture::WHOLE;
use crate::paint::projection::{Projection, corners};

/// How a picture goes over something that's bent or round, as it's seen in another. Both are 1 wide and 1 tall here, with y
/// down.
pub trait Bent: Any + Send + Sync {
    /// What of the picture shows at a point, and how deep that is: what's less deep is in front. None where none of it does.
    fn at(&self, point: Point) -> Option<(Point, f32)>;

    /// The same, and beside where it shows what would be there if it went on evenly, for a drag past its edge. None if none
    /// of it shows anywhere.
    fn near(&self, point: Point) -> Option<Point>;

    /// The box round what shows of a part of the picture, which can be a point. None if none of that does.
    fn bounds(&self, part: &Rect) -> Option<Rect>;

    /// How far across and down it goes for all of the picture's width, and then for all of its height, as most of what shows
    /// does.
    fn stretch(&self) -> [Point; 2];

    /// Whether the picture's left side meets its right, and its top its bottom, as round a ball.
    fn closes(&self) -> [bool; 2];

    /// Whether any of it shows.
    fn shows(&self) -> bool;

    /// Whether it's the same thing in the same place.
    fn same(&self, other: &dyn Bent) -> bool;
}

/// From something to what it's in.
#[derive(Clone)]
pub(crate) enum Step {
    Flat(Projection),
    Bent(Arc<dyn Bent>),
}

impl PartialEq for Step {
    fn eq(&self, other: &Step) -> bool {
        match (self, other) {
            (Step::Flat(one), Step::Flat(other)) => one == other,
            (Step::Bent(one), Step::Bent(other)) => Arc::ptr_eq(one, other) || one.same(&**other),
            _ => false,
        }
    }
}

/// From a panel out to the window, with what's flat on the way taken together.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Way(Vec<Step>);

/// What's in both, which can have no size. None if they don't touch.
fn cut(part: &Rect, by: &Rect) -> Option<Rect> {
    let (left, top) = (part.x.max(by.x), part.y.max(by.y));
    let (right, bottom) = (part.right().min(by.right()), part.bottom().min(by.bottom()));
    (left <= right && top <= bottom).then(|| Rect::new(left, top, right - left, bottom - top))
}

impl Way {
    pub fn then(mut self, step: Step) -> Way {
        match (self.0.last_mut(), step) {
            (Some(Step::Flat(last)), Step::Flat(next)) => *last = last.then(next),
            (_, step) => self.0.push(step),
        }
        self
    }

    pub fn then_all(self, other: &Way) -> Way {
        other.0.iter().cloned().fold(self, Way::then)
    }

    /// All of it at once, if nothing on it is bent.
    pub fn flat(&self) -> Option<Projection> {
        match &self.0[..] {
            [] => Some(Projection::IDENTITY),
            [Step::Flat(place)] => Some(*place),
            _ => None,
        }
    }

    /// Where a point of the window is on the panel. None if it's beside something bent, or past a horizon.
    pub fn back(&self, point: Point) -> Option<Point> {
        self.0.iter().rev().try_fold(point, |point, step| match step {
            Step::Flat(place) => place.inverse()?.apply(point),
            Step::Bent(bent) => bent.at(point).map(|(at, _)| at),
        })
    }

    /// As `back`, but it goes on past the edge of what's bent.
    pub fn near(&self, point: Point) -> Option<Point> {
        self.0.iter().rev().try_fold(point, |point, step| match step {
            Step::Flat(place) => place.inverse()?.apply(point),
            Step::Bent(bent) => bent.near(point),
        })
    }

    /// The box in the window round a part of the panel.
    pub fn out(&self, part: &Rect) -> Option<Rect> {
        self.0.iter().try_fold(*part, |part, step| match step {
            Step::Flat(place) => place.bounds(&part),
            Step::Bent(bent) => bent.bounds(&cut(&part, &WHOLE)?),
        })
    }

    /// How long one of the panel's units is in the window, across it and down it, as most of it is or as it is around a place
    /// on the panel.
    pub fn lengths(&self, around: Point) -> [f32; 2] {
        let over = |one: [Point; 2], [across, down]: [Point; 2]| {
            one.map(|way| {
                Point::new((across.x * way.x).hypot(down.x * way.y), (across.y * way.x).hypot(down.y * way.y))
            })
        };
        let start = [Point::new(1.0, 0.0), Point::new(0.0, 1.0)];
        let (ways, _) = self.0.iter().fold((start, around), |(ways, middle), step| match step {
            Step::Flat(place) => (over(ways, place.steps(middle)), place.apply(middle).unwrap_or(middle)),
            Step::Bent(bent) => (over(ways, bent.stretch()), WHOLE.center()),
        });
        ways.map(Point::length)
    }
}

/// The same place with distances of about 1, whatever units they were in. None if all of it is behind whoever looks.
pub(crate) fn evened(place: Projection, part: &Rect) -> Option<Projection> {
    let far = corners(part).map(|corner| place.place(corner)[2]).into_iter().fold(0.0, f32::max);
    (far > 0.0 && far.is_finite()).then(|| Projection(place.0.map(|entry| entry / far)))
}
