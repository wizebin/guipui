//! Where the picture on a bent or round model is seen.

use std::any::Any;
use std::sync::{Arc, OnceLock};

use glam::{Mat2, Mat3, Mat4, Vec2, Vec3, Vec4};
use guipui::geometry::{Point, Rect};
use guipui::paint::bent::Bent;

use crate::vertex::Vertex;

/// How far apart two places can be and still be the same, as a part of how large the model is or how much of the picture.
const ALIKE: f32 = 1e-3;
/// How far past its edge a triangle still is, for nothing to fall between two.
const SEAM: f32 = 1e-5;
/// How many pictures past the edge a drag can get.
const FURTHEST: f32 = 8.0;

/// The triangles of a model that one picture goes over.
#[derive(Debug)]
pub(crate) struct Wrap {
    threes: Vec<Three>,
    closes: [bool; 2],
}

#[derive(Debug)]
struct Three {
    places: [Vec3; 3],
    spots: [Vec2; 3],
    both_sides: bool,
}

impl Wrap {
    /// None if there's more on it than one picture, as where each face has all of it.
    pub fn of<'vertex>(threes: impl Iterator<Item = ([&'vertex Vertex; 3], bool)>) -> Option<Wrap> {
        let three = |(corners, both_sides): ([&Vertex; 3], bool)| Three {
            places: corners.map(|corner| Vec3::from(corner.position)),
            spots: corners.map(|corner| Vec2::from(corner.spot)),
            both_sides,
        };
        let covers = |three: &Three| area(three.spots).abs();
        let threes: Vec<Three> = threes.map(three).filter(|three| covers(three) > f32::EPSILON).collect();
        let covered: f32 = threes.iter().map(covers).sum();
        if threes.is_empty() || covered > 1.0 + ALIKE {
            return None;
        }
        let closes = [meets(&threes, |spot| spot), meets(&threes, |spot| Vec2::new(spot.y, spot.x))];
        Some(Wrap { threes, closes })
    }
}

fn area([first, second, third]: [Vec2; 3]) -> f32 {
    (second - first).perp_dot(third - first) * 0.5
}

/// Whether the edge where the first of a spot is 0 is where the one is where that's 1. At the top and bottom of a ball only one
/// of them has a corner.
fn meets(threes: &[Three], turned: impl Fn(Vec2) -> Vec2) -> bool {
    let corners = || threes.iter().flat_map(|three| three.places.into_iter().zip(three.spots));
    let edge = |from: f32| {
        let there = corners().map(|(place, spot)| (turned(spot), place));
        let there = there.filter(|(spot, _)| (spot.x - from).abs() < ALIKE).map(|(spot, place)| (spot.y, place));
        let mut there: Vec<(f32, Vec3)> = there.collect();
        there.sort_by(|(one, _), (other, _)| one.total_cmp(other));
        there.dedup_by(|(one, _), (other, _)| (*one - *other).abs() < ALIKE);
        there
    };
    let (one, other) = (edge(0.0), edge(1.0));
    let (low, high) = corners()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), (place, _)| (low.min(place), high.max(place)));
    let near = (high - low).length() * ALIKE;
    let apart = |one: &[(f32, Vec3)], other: &[(f32, Vec3)]| -> Vec<f32> {
        one.iter().filter_map(|(at, place)| Some(along(other, *at)?.distance(*place))).collect()
    };
    let apart = [apart(&one, &other), apart(&other, &one)].concat();
    apart.len() > 2 && apart.iter().all(|apart| *apart <= near)
}

/// Where an edge is at a place along it, if it goes there.
fn along(edge: &[(f32, Vec3)], at: f32) -> Option<Vec3> {
    let next = edge.partition_point(|(there, _)| *there < at - ALIKE);
    let (end, last) = *edge.get(next)?;
    if (end - at).abs() <= ALIKE {
        return Some(last);
    }
    let (start, first) = *edge.get(next.checked_sub(1)?)?;
    Some(first.lerp(last, (at - start) / (end - start)))
}

/// A `Wrap` as it's seen, which is worked out when it's first asked about.
pub(crate) struct Seen {
    wrap: Arc<Wrap>,
    seen: Mat4,
    faces: OnceLock<Vec<Face>>,
    stretch: OnceLock<[Point; 2]>,
    any: OnceLock<bool>,
}

/// A triangle that faces whoever looks. Places are across, down and away, to be divided by the last.
struct Face {
    places: [Vec3; 3],
    depths: Vec3,
    spots: [Vec2; 3],
    /// From a place to how much of each corner is there.
    back: Mat3,
}

/// Part of a triangle's edge, or a corner of a piece of it.
#[derive(Clone, Copy)]
struct Bit {
    place: Vec3,
    depth: f32,
    spot: Vec2,
}

impl Bit {
    fn toward(self, other: Bit, along: f32) -> Bit {
        Bit {
            place: self.place.lerp(other.place, along),
            depth: self.depth + (other.depth - self.depth) * along,
            spot: self.spot.lerp(other.spot, along),
        }
    }
}

fn on_screen(place: Vec3) -> Vec2 {
    place.truncate() / place.z
}

impl Face {
    fn new(three: &Three, seen: &Mat4) -> Option<Face> {
        let whole: [Vec4; 3] = three.places.map(|place| *seen * place.extend(1.0));
        let places = whole.map(|at| Vec3::new((at.x + at.w) * 0.5, (at.w - at.y) * 0.5, at.w));
        if places.iter().all(|place| place.z <= 0.0) {
            return None;
        }
        let corners = Mat3::from_cols_array_2d(&places.map(|place| place.to_array()));
        let turned = corners.determinant();
        let back = corners.inverse();
        // It goes down the screen here, so what's anticlockwise is the other way round.
        let faces = turned < 0.0 || three.both_sides && turned > 0.0;
        let depths = Vec3::from(whole.map(|at| at.z));
        (faces && back.is_finite()).then_some(Face { places, depths, spots: three.spots, back })
    }

    /// Whether it may be in view, for all but one that's just past a corner of that.
    fn is_in_view(&self) -> bool {
        let sides: [fn(&Vec3) -> bool; 4] = [|at| at.x < 0.0, |at| at.x > at.z, |at| at.y < 0.0, |at| at.y > at.z];
        !sides.iter().any(|past| self.places.iter().all(past))
    }

    /// How much of the screen it covers, and how far across and down that its picture's width and height go there.
    fn stretch(&self) -> Option<(f32, Vec2, Vec2)> {
        let within: [&dyn Fn(&Bit) -> f32; 6] = [
            &|bit| bit.depth,
            &|bit| bit.place.z - bit.depth,
            &|bit| bit.place.x,
            &|bit| bit.place.z - bit.place.x,
            &|bit| bit.place.y,
            &|bit| bit.place.z - bit.place.y,
        ];
        let corners = self.corners();
        let bits = if corners.iter().all(|bit| within.iter().all(|inside| inside(bit) >= 0.0)) {
            corners.to_vec()
        } else {
            within.iter().fold(corners.to_vec(), |bits, inside| cut(&bits, inside))
        };
        let places: Vec<Vec2> = bits.iter().filter(|bit| bit.place.z > 0.0).map(|bit| on_screen(bit.place)).collect();
        let first = *places.first()?;
        let fan = places.windows(2).map(|pair| (pair[0] - first).perp_dot(pair[1] - first));
        let covers = fan.sum::<f32>().abs();
        let middle = places.iter().sum::<Vec2>() / places.len() as f32;
        let back = Mat2::from_cols(self.way(middle, Vec2::X), self.way(middle, Vec2::Y)).inverse();
        (covers > 0.0 && back.is_finite()).then_some((covers, back.x_axis, back.y_axis))
    }

    fn spot(&self, parts: Vec3) -> Vec2 {
        let [first, second, third] = self.spots;
        first * parts.x + second * parts.y + third * parts.z
    }

    /// How deep it is there, and what of the picture is.
    fn at(&self, point: Vec2) -> Option<(f32, Vec2)> {
        let parts = self.back * point.extend(1.0);
        let all = parts.element_sum();
        if parts.min_element() < -SEAM * all.abs() || all <= 0.0 {
            return None;
        }
        let depth = parts.dot(self.depths);
        (0.0..=1.0).contains(&depth).then(|| (depth, self.spot(parts) / all))
    }

    /// Which way the picture goes from a place on it, for a way on the screen.
    fn way(&self, point: Vec2, went: Vec2) -> Vec2 {
        let (parts, more) = (self.back * point.extend(1.0), self.back * went.extend(0.0));
        let all = parts.element_sum();
        (self.spot(more) - self.spot(parts) / all * more.element_sum()) / all
    }

    fn corners(&self) -> [Bit; 3] {
        let depths = self.depths.to_array();
        [0, 1, 2].map(|at| Bit { place: self.places[at], depth: depths[at], spot: self.spots[at] })
    }

    /// The closest to a point of all that's along its edges, and how far that is.
    fn closest(&self, point: Vec2) -> Option<(f32, Vec2, Vec2)> {
        let corners = self.corners();
        let edges = [(0, 1), (1, 2), (2, 0)].map(|(from, to)| (corners[from], corners[to]));
        let edges = edges.into_iter().filter(|(from, to)| from.place.z > 0.0 && to.place.z > 0.0);
        let all = edges.map(|(from, to)| {
            let (start, end) = (on_screen(from.place), on_screen(to.place));
            let way = end - start;
            let along = ((point - start).dot(way) / way.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
            let there = start + way * along;
            // What's further away is more of it in less.
            let (near, far) = ((1.0 - along) / from.place.z, along / to.place.z);
            (there.distance_squared(point), there, from.spot.lerp(to.spot, far / (near + far)))
        });
        all.min_by(|(one, ..), (other, ..)| one.total_cmp(other))
    }

    /// The box round a part of the picture that's on it.
    fn bounds(&self, low: Vec2, high: Vec2) -> Option<(Vec2, Vec2)> {
        let [first, second, third] = self.spots;
        let (least, most) = (first.min(second).min(third), first.max(second).max(third));
        if least.cmpgt(high).any() || most.cmplt(low).any() {
            return None;
        }
        let whole = self.places.iter().zip(self.depths.to_array());
        let whole = whole.into_iter().all(|(place, depth)| depth >= 0.0 && depth <= place.z);
        let around = |places: &mut dyn Iterator<Item = Vec3>| {
            places
                .map(on_screen)
                .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(low, high), at| (low.min(at), high.max(at)))
        };
        if whole && least.cmpge(low).all() && most.cmple(high).all() {
            return Some(around(&mut self.places.iter().copied()));
        }
        let within: [&dyn Fn(&Bit) -> f32; 6] = [
            &|bit| bit.spot.x - low.x,
            &|bit| high.x - bit.spot.x,
            &|bit| bit.spot.y - low.y,
            &|bit| high.y - bit.spot.y,
            &|bit| bit.depth,
            &|bit| bit.place.z - bit.depth,
        ];
        let left = within.iter().fold(self.corners().to_vec(), |bits, inside| cut(&bits, inside));
        let mut places = left.iter().map(|bit| bit.place).filter(|place| place.z > 0.0).peekable();
        places.peek()?;
        Some(around(&mut places))
    }
}

/// What's left of a shape where this is 0 or more.
fn cut(bits: &[Bit], inside: impl Fn(&Bit) -> f32) -> Vec<Bit> {
    let mut left = Vec::with_capacity(bits.len() + 1);
    for (bit, next) in bits.iter().zip(bits.iter().cycle().skip(1)) {
        let (here, there) = (inside(bit), inside(next));
        if here >= 0.0 {
            left.push(*bit);
        }
        if (here >= 0.0) != (there >= 0.0) {
            left.push(bit.toward(*next, here / (here - there)));
        }
    }
    left
}

/// How far across and down the screen the picture's width and height go, over all that shows. Ways that are turned round are as
/// long as the rest, as on a ball that's seen from its top.
fn stretch(faces: &[Face]) -> [Point; 2] {
    let (mut across, mut down, mut all) = (Vec2::ZERO, Vec2::ZERO, 0.0);
    for (covers, right, below) in faces.iter().filter_map(Face::stretch) {
        across += right * right * covers;
        down += below * below * covers;
        all += covers;
    }
    let even = |sum: Vec2| {
        let root = (sum / all).map(f32::sqrt);
        Point::new(root.x, root.y)
    };
    if all > 0.0 { [even(across), even(down)] } else { [Point::new(1.0, 0.0), Point::new(0.0, 1.0)] }
}

impl Seen {
    pub fn new(wrap: Arc<Wrap>, seen: Mat4) -> Seen {
        Seen { wrap, seen, faces: OnceLock::new(), stretch: OnceLock::new(), any: OnceLock::new() }
    }

    fn facing(&self) -> impl Iterator<Item = Face> {
        self.wrap.threes.iter().filter_map(|three| Face::new(three, &self.seen))
    }

    fn faces(&self) -> &[Face] {
        self.faces.get_or_init(|| self.facing().collect())
    }
}

impl Bent for Seen {
    fn at(&self, point: Point) -> Option<(Point, f32)> {
        let point = Vec2::new(point.x, point.y);
        let found = self.faces().iter().filter_map(|face| face.at(point));
        let (depth, spot) = found.min_by(|(one, _), (other, _)| one.total_cmp(other))?;
        Some((Point::new(spot.x.clamp(0.0, 1.0), spot.y.clamp(0.0, 1.0)), depth))
    }

    fn near(&self, point: Point) -> Option<Point> {
        if let Some((there, _)) = self.at(point) {
            return Some(there);
        }
        let [across, down] = self.stretch();
        let point = Vec2::new(point.x, point.y);
        let found = self.faces().iter().filter_map(|face| Some((face, face.closest(point)?)));
        let (face, (_, there, spot)) = found.min_by(|(_, (one, ..)), (_, (other, ..))| one.total_cmp(other))?;
        // At the edge of a ball the picture goes by so fast that only which way it goes is of use.
        let way = face.way(there, point - there).normalize_or_zero();
        let (across, down) = (Vec2::new(across.x, across.y), Vec2::new(down.x, down.y));
        let long = (across * way.x).length().hypot((down * way.y).length());
        let past = if long > 0.0 { way * (there.distance(point) / long).min(FURTHEST) } else { Vec2::ZERO };
        Some(Point::new(spot.x + past.x, spot.y + past.y))
    }

    fn bounds(&self, part: &Rect) -> Option<Rect> {
        let low = Vec2::new(part.x, part.y) - SEAM;
        let high = Vec2::new(part.right(), part.bottom()) + SEAM;
        let found = self.faces().iter().filter_map(|face| face.bounds(low, high));
        let (low, high) = found.reduce(|(low, high), (least, most)| (low.min(least), high.max(most)))?;
        Some(Rect::new(low.x, low.y, high.x - low.x, high.y - low.y))
    }

    fn stretch(&self) -> [Point; 2] {
        *self.stretch.get_or_init(|| stretch(self.faces()))
    }

    fn closes(&self) -> [bool; 2] {
        self.wrap.closes
    }

    fn shows(&self) -> bool {
        *self.any.get_or_init(|| self.facing().any(|face| face.is_in_view()))
    }

    fn same(&self, other: &dyn Bent) -> bool {
        let other = (other as &dyn Any).downcast_ref::<Seen>();
        other.is_some_and(|other| Arc::ptr_eq(&self.wrap, &other.wrap) && self.seen == other.seen)
    }
}
