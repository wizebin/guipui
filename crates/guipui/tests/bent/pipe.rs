//! A pipe that a picture goes round, seen from its side.

use std::any::Any;
use std::f32::consts::TAU;

use guipui::geometry::{Point, Rect};
use guipui::paint::bent::Bent;

/// How far round it is turned, from 0 to 1. At 0 the picture's two sides meet at the front of it, and at 0.5 at the back.
pub struct Pipe(pub f32);

/// All of the picture would be this many times as wide as the pipe, as most of it is.
const ACROSS: f32 = 2.0;

impl Pipe {
    fn angle(&self, across: f32) -> f32 {
        TAU * (across + self.0)
    }
}

impl Bent for Pipe {
    fn at(&self, point: Point) -> Option<(Point, f32)> {
        let inside = (0.0..=1.0).contains(&point.x) && (0.0..=1.0).contains(&point.y);
        let angle = (point.x * 2.0 - 1.0).asin();
        inside.then(|| (Point::new((angle / TAU - self.0).rem_euclid(1.0), point.y), 0.5 - angle.cos() * 0.1))
    }

    fn near(&self, point: Point) -> Option<Point> {
        let edge = Point::new(point.x.clamp(0.0, 1.0), point.y.clamp(0.0, 1.0));
        let past = point - edge;
        self.at(edge).map(|(at, _)| at + Point::new(past.x / ACROSS, past.y))
    }

    fn bounds(&self, part: &Rect) -> Option<Rect> {
        const PIECES: usize = 400;
        let places = (0..=PIECES).map(|piece| self.angle(part.x + part.width * piece as f32 / PIECES as f32));
        let places = places.filter(|angle| angle.cos() > 0.0).map(|angle| 0.5 + 0.5 * angle.sin());
        let (left, right) = places.fold((f32::MAX, f32::MIN), |(left, right), at| (left.min(at), right.max(at)));
        (left <= right).then(|| Rect::new(left, part.y, right - left, part.height))
    }

    fn stretch(&self) -> [Point; 2] {
        [Point::new(ACROSS, 0.0), Point::new(0.0, 1.0)]
    }

    fn closes(&self) -> [bool; 2] {
        [true, false]
    }

    fn shows(&self) -> bool {
        true
    }

    fn same(&self, other: &dyn Bent) -> bool {
        (other as &dyn Any).downcast_ref::<Pipe>().is_some_and(|other| other.0 == self.0)
    }
}
