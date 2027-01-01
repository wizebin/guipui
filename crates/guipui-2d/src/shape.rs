//! Circles, boxes, lines and polygons, all with smooth edges.

use glam::Vec2;
use guipui::geometry::{Point, Rect};
use guipui::paint::Color;

use crate::cut::{signed, triangles};
use crate::frame::{Draw, Frame};
use crate::vertex::{ADDS, BOX, LINE, SOFT, SOLID, Vertex, bytes};

/// Beyond this many times its width a corner isn't drawn to its point.
const LONGEST: f32 = 3.0;
const TINY: f32 = 1e-6;

/// A box or a circle, to give to `frame.draw`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    middle: Vec2,
    half: Vec2,
    radius: f32,
    ring: f32,
    turn: f32,
    color: Color,
    adds: bool,
    soft: bool,
}

pub fn circle(middle: impl Into<Point>, radius: f32, color: Color) -> Shape {
    Shape { radius, ..filled(middle.into().into(), Vec2::splat(radius), color) }
}

pub fn rect(area: Rect, color: Color) -> Shape {
    filled(area.center().into(), Vec2::new(area.width, area.height).abs() * 0.5, color)
}

fn filled(middle: Vec2, half: Vec2, color: Color) -> Shape {
    Shape { middle, half, radius: 0.0, ring: 0.0, turn: 0.0, color, adds: false, soft: false }
}

impl Shape {
    pub fn rounded(self, radius: f32) -> Shape {
        Shape { radius, ..self }
    }

    /// Only its edge, this wide and inside of it.
    pub fn ring(self, width: f32) -> Shape {
        Shape { ring: width, ..self }
    }

    /// Round its middle, in radians.
    pub fn turned(self, angle: f32) -> Shape {
        Shape { turn: angle, ..self }
    }

    /// Fades from its middle to nothing at its edge, as light and shadows do.
    pub fn soft(self) -> Shape {
        Shape { soft: true, ..self }
    }

    /// Makes what's behind it brighter and never darker.
    pub fn adds(self) -> Shape {
        Shape { adds: true, ..self }
    }
}

impl Draw for Shape {
    fn draw(&self, frame: &mut Frame) {
        let Shape { middle, half, .. } = *self;
        if !(half.x > 0.0 && half.y > 0.0) {
            return;
        }
        let radius = self.radius.clamp(0.0, half.min_element());
        let corner = |across: f32, down: f32| Vertex {
            place: middle.into(),
            offset: Vec2::from_angle(self.turn).into(),
            at: [half.x * across, half.y * down],
            shape: [half.x, half.y, radius, self.ring.max(0.0)],
            color: bytes(self.color),
            kind: BOX + if self.adds { ADDS } else { 0 } + if self.soft { SOFT } else { 0 },
            ..Vertex::default()
        };
        frame.quad(None, [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)]);
    }
}

/// A line through any number of places, to give to `frame.draw`.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    points: Vec<Vec2>,
    width: f32,
    color: Color,
    closed: bool,
    adds: bool,
}

/// With round ends and corners. One that's thinner than a pixel is a pixel wide and fainter.
pub fn line(points: impl IntoIterator<Item = impl Into<Point>>, width: f32, color: Color) -> Line {
    let mut points: Vec<Vec2> = points.into_iter().map(|place| place.into().into()).collect();
    points.dedup_by(|next, before| next.distance_squared(*before) < TINY * TINY);
    Line { points, width, color, closed: false, adds: false }
}

impl Line {
    /// Goes back to where it began.
    pub fn closed(self) -> Line {
        Line { closed: true, ..self }
    }

    /// Makes what's behind it brighter and never darker.
    pub fn adds(self) -> Line {
        Line { adds: true, ..self }
    }
}

/// How an end of a part of a line is cut, as how much further along it is at its left side for each unit of width. None is
/// a round end.
fn joint(before: Vec2, after: Vec2, radius: f32, shortest: f32) -> Option<f32> {
    let both = (before + after).try_normalize()?;
    let (along, across) = (both.dot(before), both.perp_dot(before).abs());
    // Where it doubles back, or the next corner is nearer than this one reaches, they're laid over each other.
    let slope = across / along.max(TINY);
    (slope < LONGEST && slope * radius < shortest).then_some(before.perp_dot(after).signum() * slope)
}

impl Draw for Line {
    fn draw(&self, frame: &mut Frame) {
        let (points, radius) = (&self.points, self.width.max(0.0) * 0.5);
        if let [only] = points[..] {
            return Shape { adds: self.adds, ..circle(only, radius, self.color) }.draw(frame);
        }
        let closes = self.closed && points.len() > 2 && points.first() != points.last();
        let ends: Vec<(Vec2, Vec2)> = points
            .iter()
            .zip(points.iter().skip(1).chain(points.first().filter(|_| closes)))
            .map(|(a, b)| (*a, *b))
            .collect();
        let loops = self.closed && points.len() > 2;
        let way = |(from, to): (Vec2, Vec2)| (to - from).normalize_or(Vec2::X);
        let long = |(from, to): (Vec2, Vec2)| from.distance(to);
        let count = ends.len();
        let joined = |at: usize, next: usize| {
            joint(way(ends[at]), way(ends[next]), radius, long(ends[at]).min(long(ends[next])))
        };
        for (at, (from, to)) in ends.iter().enumerate() {
            let along = way((*from, *to));
            let half = from.distance(*to) * 0.5;
            let starts = (at > 0 || loops).then(|| joined((at + count - 1) % count, at)).flatten();
            let stops = (at + 1 < count || loops).then(|| joined(at, (at + 1) % count)).flatten();
            let corner = |end: f32, side: f32, cut: Option<f32>| {
                // The far side of a bend is further along, and the near side less far.
                let lean = cut.map_or(end, |slope| -slope * side * end);
                Vertex {
                    place: ((*from + *to) * 0.5).into(),
                    offset: [lean, side],
                    at: [half * end + lean * radius, side * radius],
                    shape: [half, radius, along.x, along.y],
                    color: bytes(self.color),
                    kind: LINE + if self.adds { ADDS } else { 0 },
                    ..Vertex::default()
                }
            };
            let corners = [
                corner(-1.0, -1.0, starts),
                corner(1.0, -1.0, stops),
                corner(1.0, 1.0, stops),
                corner(-1.0, 1.0, starts),
            ];
            frame.quad(None, corners);
        }
    }
}

/// Whatever is inside an outline, to give to `frame.draw`.
#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    outlines: Vec<Outline>,
    color: Color,
    adds: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Outline {
    points: Vec<Vec2>,
    cut: Vec<[u32; 3]>,
}

/// Any outline that doesn't cross itself, going either way round. Cutting up one of thousands of points takes a while, so
/// have it in a `Kept`.
pub fn polygon(points: impl IntoIterator<Item = impl Into<Point>>, color: Color) -> Polygon {
    let mut points: Vec<Vec2> = points.into_iter().map(|place| place.into().into()).collect();
    points.dedup_by(|next, before| next.distance_squared(*before) < TINY * TINY);
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if signed(&points) < 0.0 {
        points.reverse();
    }
    Polygon { outlines: vec![Outline { cut: triangles(&points), points }], color, adds: false }
}

/// What's between a line from left to right and a level, as the ground or what's under a chart's line. Any number of
/// points cost little.
pub fn area(tops: impl IntoIterator<Item = impl Into<Point>>, level: f32, color: Color) -> Polygon {
    let tops: Vec<Vec2> = tops.into_iter().map(|place| place.into().into()).collect();
    // Each side of the level is an outline of its own, as one of both would cross itself.
    let mut runs = vec![Vec::new()];
    for (at, top) in tops.iter().enumerate() {
        let crosses =
            at.checked_sub(1).map(|before| tops[before]).filter(|had| (had.y - level) * (top.y - level) < 0.0);
        if let Some(had) = crosses {
            let middle = had.lerp(*top, (level - had.y) / (top.y - had.y));
            runs.last_mut().expect("there's always one").push(middle);
            runs.push(vec![middle]);
        }
        runs.last_mut().expect("there's always one").push(*top);
        if top.y == level {
            runs.push(vec![*top]);
        }
    }
    let outlines =
        runs.iter().filter(|run| run.iter().any(|top| top.y != level)).map(|run| under(run, level)).collect();
    Polygon { outlines, color, adds: false }
}

fn under(tops: &[Vec2], level: f32) -> Outline {
    let (count, last) = (tops.len() as u32, 2 * tops.len() as u32);
    let points = tops.iter().copied().chain(tops.iter().rev().map(|top| Vec2::new(top.x, level))).collect();
    let cut = (1..count).flat_map(|at| [[at - 1, at, last - 1 - at], [at - 1, last - 1 - at, last - at]]).collect();
    Outline { points, cut }
}

impl Polygon {
    /// Makes what's behind it brighter and never darker.
    pub fn adds(self) -> Polygon {
        Polygon { adds: true, ..self }
    }
}

impl Draw for Polygon {
    fn draw(&self, frame: &mut Frame) {
        for outline in &self.outlines {
            outline.draw(self, frame);
        }
    }
}

impl Outline {
    fn draw(&self, of: &Polygon, frame: &mut Frame) {
        let (points, count) = (&self.points, self.points.len());
        if count < 3 {
            return;
        }
        let round = signed(points).signum();
        let least = points.iter().copied().reduce(Vec2::min).unwrap_or_default();
        let most = points.iter().copied().reduce(Vec2::max).unwrap_or_default();
        let out = |from: Vec2, to: Vec2| -round * (to - from).normalize_or_zero().perp();
        // Each corner is half a pixel in, where it's solid, and half a pixel out, where it's gone.
        let corners = (0..count).flat_map(|at| {
            let (before, here, after) = (points[(at + count - 1) % count], points[at], points[(at + 1) % count]);
            let (one, other) = (out(before, here), out(here, after));
            // Where two corners are in one place, there's a side of no length between them.
            let (one, other) = if one == Vec2::ZERO { (other, other) } else { (one, other) };
            let other = if other == Vec2::ZERO { one } else { other };
            let both = (one + other).normalize_or(one);
            let away = both / both.dot(one).max(1.0 / LONGEST) * 0.5;
            [(-away, 1.0), (away, 0.0)].map(|(offset, solid)| Vertex {
                place: here.into(),
                offset: offset.into(),
                at: [solid, 0.0],
                shape: [least.x, least.y, most.x, most.y],
                color: bytes(of.color),
                kind: SOLID + if of.adds { ADDS } else { 0 },
                ..Vertex::default()
            })
        });
        let inside = self.cut.iter().flatten().map(|place| place * 2);
        let edges = (0..count as u32).flat_map(|at| {
            let (here, next) = (at * 2, (at + 1) % count as u32 * 2);
            [here, here + 1, next + 1, here, next + 1, next]
        });
        frame.mesh(None, corners, inside.chain(edges));
    }
}
