//! Lines and curves drawn as they are, without a picture in between, so that they're cheap to change and stay sharp.

use std::sync::Arc;

use resvg::tiny_skia::{self, PathSegment};

use crate::geometry::{Point, Rect, Size};
use crate::paint::Color;
use crate::paint::canvas::Path;
use crate::paint::raster::coverage;

/// How far a curve may be from the straight pieces it's drawn as, in pixels.
const FLATNESS: f32 = 0.05;
const MOST_PIECES: f32 = 200.0;
/// Room for a soft edge, in pixels.
const SOFT: f32 = 1.0;
/// Closer than this is the same place.
const NEAR: f32 = 0.001;
/// How much further out than the edge a corner's tip may be. A sharper one is rounded.
const LONGEST_TIP: f32 = 1.5;

/// A line of a width along a path, with round ends and corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    path: Option<tiny_skia::Path>,
    pub width: f32,
    pub color: Color,
}

impl Stroke {
    pub fn new(path: &Path, width: f32, color: Color) -> Stroke {
        Stroke { path: path.finished(), width, color }
    }

    /// What it's drawn within.
    pub fn bounds(&self) -> Option<Rect> {
        let bounds = self.path.as_ref()?.bounds();
        let edge = self.width * 0.5;
        Some(Rect::new(
            bounds.left() - edge,
            bounds.top() - edge,
            bounds.width() + self.width,
            bounds.height() + self.width,
        ))
    }

    /// How far a point is from the middle of the line, as for finding the one that's pressed.
    pub fn distance(&self, point: Point) -> f32 {
        let pieces = self.runs(FLATNESS).into_iter().flat_map(|run| {
            let ends = run.windows(2).map(|ends| (ends[0], ends[1])).collect::<Vec<_>>();
            ends.into_iter().map(|(from, to)| {
                let length = (to - from).length();
                let piece = Piece { corners: [point; 4], from, along: scaled(to - from, length.recip()), start: 0.0 };
                piece.distance(point, length)
            })
        });
        pieces.fold(f32::INFINITY, f32::min)
    }

    /// The points of each of its parts, with curves made of straight pieces.
    fn runs(&self, flatness: f32) -> Vec<Vec<Point>> {
        let (mut runs, mut run) = (Vec::new(), Vec::<Point>::new());
        let at = |point: tiny_skia::Point| Point::new(point.x, point.y);
        for segment in self.path.iter().flat_map(|path| path.segments()) {
            let from = run.last().copied().unwrap_or(Point::ZERO);
            match segment {
                PathSegment::MoveTo(to) => {
                    runs.push(std::mem::replace(&mut run, vec![at(to)]));
                }
                PathSegment::LineTo(to) => add(&mut run, at(to)),
                PathSegment::QuadTo(bend, to) => {
                    let (bend, to) = (at(bend), at(to));
                    let first = from + scaled(bend - from, 2.0 / 3.0);
                    curve(&mut run, [from, first, to + scaled(bend - to, 2.0 / 3.0), to], flatness);
                }
                PathSegment::CubicTo(first, second, to) => {
                    curve(&mut run, [from, at(first), at(second), at(to)], flatness);
                }
                PathSegment::Close => {
                    if let Some(start) = run.first().copied() {
                        add(&mut run, start);
                    }
                }
            }
        }
        runs.push(run);
        runs.retain(|run| run.len() > 1);
        runs
    }

    /// The pieces to draw it with, in pixels before what it's in is transformed, which makes it `stretch` times larger.
    pub fn ribbons(&self, corner: Point, scale: f32, stretch: f32) -> Vec<Ribbon> {
        let half = (self.width * scale * 0.5).max(0.5 / stretch);
        let reach = half + SOFT / stretch;
        let place = |point: &Point| scaled(*point + corner, scale);
        let mut ribbons = Vec::new();
        for run in self.runs(FLATNESS / (scale * stretch)) {
            let points: Vec<Point> = run.iter().map(place).collect();
            let mut first = 0;
            for middle in 1..points.len() {
                let ends = middle + 1 == points.len();
                if ends || tip(points[middle - 1], points[middle], points[middle + 1], reach).is_none() {
                    ribbons.push(Ribbon::along(&points[first..=middle], half, reach));
                    first = middle;
                }
            }
        }
        ribbons
    }

    /// One narrower than a pixel is drawn as wide as one, but fainter.
    pub fn faintness(&self, scale: f32, stretch: f32) -> f32 {
        (self.width * scale * stretch).clamp(0.0, 1.0)
    }
}

fn scaled(point: Point, by: f32) -> Point {
    Point::new(point.x * by, point.y * by)
}

fn dot(one: Point, other: Point) -> f32 {
    one.x * other.x + one.y * other.y
}

/// A quarter turn.
fn aside(point: Point) -> Point {
    Point::new(-point.y, point.x)
}

fn add(run: &mut Vec<Point>, to: Point) {
    if run.last().is_none_or(|last| (to - *last).length() > NEAR) {
        run.push(to);
    }
}

fn curve(run: &mut Vec<Point>, [from, first, second, to]: [Point; 4], flatness: f32) {
    let bend = |one: Point, middle: Point, other: Point| (one + other - scaled(middle, 2.0)).length();
    let most = bend(from, first, second).max(bend(first, second, to));
    let count = (most * 0.75 / flatness).sqrt().ceil().clamp(1.0, MOST_PIECES);
    for step in 1..=count as usize {
        let part = step as f32 / count;
        let rest = 1.0 - part;
        let weighed = scaled(from, rest * rest * rest)
            + scaled(first, 3.0 * rest * rest * part)
            + scaled(second, 3.0 * rest * part * part)
            + scaled(to, part * part * part);
        add(run, weighed);
    }
}

/// From a corner to its outer tip, that far from both sides. None if it's too sharp for one.
fn tip(before: Point, corner: Point, after: Point, reach: f32) -> Option<Point> {
    let (came, goes) = (corner - before, after - corner);
    let shortest = came.length().min(goes.length());
    let (came, goes) = (scaled(came, came.length().recip()), scaled(goes, goes.length().recip()));
    let middle = aside(came + goes);
    let length = middle.length();
    let further = 2.0 / length.max(NEAR);
    let back = reach * (further * further - 1.0).max(0.0).sqrt();
    (further < LONGEST_TIP && back < shortest).then(|| scaled(middle, reach * further / length))
}

/// Pieces that meet without covering each other, so that one that can be seen through is even all along.
#[derive(Clone, Debug)]
pub struct Ribbon {
    pub pieces: Vec<Piece>,
    pub length: f32,
    /// Half its width.
    pub half: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub corners: [Point; 4],
    from: Point,
    along: Point,
    start: f32,
}

impl Ribbon {
    fn along(points: &[Point], half: f32, reach: f32) -> Ribbon {
        let (mut pieces, mut length) = (Vec::with_capacity(points.len() - 1), 0.0);
        let last = points.len() - 1;
        for place in 0..last {
            let (from, to) = (points[place], points[place + 1]);
            let long = (to - from).length();
            let along = scaled(to - from, long.recip());
            let (side, beyond) = (scaled(aside(along), reach), scaled(along, reach));
            let joint = |middle: usize| {
                tip(points[middle - 1], points[middle], points[middle + 1], reach)
                    .map_or([points[middle] - side, points[middle] + side], |tip| {
                        [points[middle] - tip, points[middle] + tip]
                    })
            };
            let [one, other] = if place == 0 { [from - beyond - side, from - beyond + side] } else { joint(place) };
            let [next, across] =
                if place + 1 == last { [to + beyond - side, to + beyond + side] } else { joint(place + 1) };
            pieces.push(Piece { corners: [one, next, across, other], from, along, start: length });
            length += long;
        }
        Ribbon { pieces, length, half }
    }

    /// How much of the pixel there is covered.
    pub fn covers(&self, piece: &Piece, point: Point, stretch: f32) -> f32 {
        coverage((piece.distance(point, self.length) - self.half) * stretch)
    }
}

impl Piece {
    /// How far along the whole ribbon a point is, and how far aside.
    pub fn place(&self, point: Point) -> [f32; 2] {
        let from = point - self.from;
        [self.start + dot(from, self.along), dot(from, aside(self.along))]
    }

    fn distance(&self, point: Point, length: f32) -> f32 {
        let [along, aside] = self.place(point);
        (-along).max(along - length).max(0.0).hypot(aside)
    }

    pub fn bounds(&self) -> Rect {
        bounds(&self.corners)
    }
}

pub(crate) fn bounds(points: &[Point; 4]) -> Rect {
    let spot = |point: &Point| Rect::new(point.x, point.y, 0.0, 0.0);
    points.iter().map(spot).reduce(|all, next| all.around(&next)).unwrap_or(Rect::ZERO)
}

/// What a `strokes` element shows.
#[derive(Clone, Debug)]
pub struct Strokes(Arc<[Stroke]>);

impl Strokes {
    pub fn all(&self) -> &[Stroke] {
        &self.0
    }

    /// From the corner of the element to the furthest of them.
    pub(crate) fn size(&self) -> Size {
        self.bounds().map_or(Size::ZERO, |all| Size::new(all.right().max(0.0), all.bottom().max(0.0)))
    }

    pub(crate) fn bounds(&self) -> Option<Rect> {
        self.0.iter().filter_map(Stroke::bounds).reduce(|all, next| all.around(&next))
    }
}

impl PartialEq for Strokes {
    fn eq(&self, other: &Strokes) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl FromIterator<Stroke> for Strokes {
    fn from_iter<All: IntoIterator<Item = Stroke>>(all: All) -> Strokes {
        Strokes(all.into_iter().collect())
    }
}
