//! Where a turned or tilted element comes out, and which part of it a place on the screen is.

use std::array::from_fn;

use crate::geometry::{Point, Rect};

const LEAST_AREA: f32 = 1e-9;
const NEAREST: f32 = 1e-4;
const EVEN: f32 = 1e-4;
const FLATTEST: f32 = 0.02;
/// How many sizes things are drawn at between one and twice as large.
const DETAILS: f32 = 4.0;
/// How far past one of those sizes it goes before the next is drawn, in steps. What only swells a little as it moves stays as it was.
const DETAIL_SLACK: f32 = 0.3;
const LEAST_DETAIL: f32 = 0.25;
const MOST_DETAIL: f32 = 16.0;

/// Where each place on something flat shows, with perspective. Rows of a matrix taking a place and 1 to the place shown,
/// times how far away it is, and how far. That's 1 for something that isn't raised or turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection(pub [f32; 9]);

impl Projection {
    pub const IDENTITY: Projection = Projection([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    pub const NOWHERE: Projection = Projection([0.0; 9]);

    pub fn translate(by: Point) -> Projection {
        Projection([1.0, 0.0, by.x, 0.0, 1.0, by.y, 0.0, 0.0, 1.0])
    }

    pub fn scale(by: Point) -> Projection {
        Projection([by.x, 0.0, 0.0, 0.0, by.y, 0.0, 0.0, 0.0, 1.0])
    }

    pub fn rotate(radians: f32) -> Projection {
        let (sin, cos) = radians.sin_cos();
        Projection([cos, -sin, 0.0, sin, cos, 0.0, 0.0, 0.0, 1.0])
    }

    pub fn turn(turn: Turn, lift: f32, distance: f32) -> Projection {
        let [across, down, out] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, lift]].map(|at| turn.apply(at));
        let far = |at: [f32; 3]| if distance > 0.0 { -at[2] / distance } else { 0.0 };
        Projection([across[0], down[0], out[0], across[1], down[1], out[1], far(across), far(down), 1.0 + far(out)])
    }

    pub fn then(self, next: Projection) -> Projection {
        let (first, second) = (self.0, next.0);
        Projection(from_fn(|at| {
            let (row, column) = (at / 3, at % 3);
            (0..3).map(|along| second[row * 3 + along] * first[along * 3 + column]).sum()
        }))
    }

    pub fn place(&self, point: Point) -> [f32; 3] {
        let row = |at: usize| self.0[at] * point.x + self.0[at + 1] * point.y + self.0[at + 2];
        [row(0), row(3), row(6)]
    }

    pub fn apply(&self, point: Point) -> Option<Point> {
        let [x, y, far] = self.place(point);
        (far > NEAREST).then(|| Point::new(x / far, y / far))
    }

    fn determinant(&self) -> f32 {
        let matrix = self.0;
        matrix[0] * (matrix[4] * matrix[8] - matrix[5] * matrix[7])
            - matrix[1] * (matrix[3] * matrix[8] - matrix[5] * matrix[6])
            + matrix[2] * (matrix[3] * matrix[7] - matrix[4] * matrix[6])
    }

    pub fn inverse(&self) -> Option<Projection> {
        let determinant = self.determinant();
        if determinant.abs() < LEAST_AREA {
            return None;
        }
        let matrix = self.0;
        let minor = |one: usize, two: usize, three: usize, four: usize| {
            (matrix[one] * matrix[four] - matrix[two] * matrix[three]) / determinant
        };
        Some(Projection([
            minor(4, 5, 7, 8),
            minor(2, 1, 8, 7),
            minor(1, 2, 4, 5),
            minor(5, 3, 8, 6),
            minor(0, 2, 6, 8),
            minor(2, 0, 5, 3),
            minor(3, 4, 6, 7),
            minor(1, 0, 7, 6),
            minor(0, 1, 3, 4),
        ]))
    }

    /// How far across and down one unit goes there, across and then down.
    pub(crate) fn steps(&self, at: Point) -> [Point; 2] {
        let [x, y, far] = self.place(at);
        let far = far.max(NEAREST);
        let step = |column: usize| {
            let toward = self.0[6 + column] / far;
            Point::new((self.0[column] - x * toward) / far, (self.0[3 + column] - y * toward) / far)
        };
        [step(0), step(1)]
    }

    pub fn even_stretch(&self) -> Option<f32> {
        let flat = self.0[6] == 0.0 && self.0[7] == 0.0;
        let [across, down] = self.steps(Point::ZERO);
        let (wide, tall) = (across.x.hypot(across.y), down.x.hypot(down.y));
        let square = across.x * down.x + across.y * down.y;
        (flat && (wide - tall).abs() < EVEN * wide && square.abs() < EVEN * wide * tall).then_some(wide)
    }

    /// How much larger it's shown and where its corner goes, if it's neither turned nor stretched one way.
    pub fn upright(&self) -> Option<(f32, Point)> {
        let [across, skewed, x, turned, down, y, ..] = self.0;
        let level = skewed == 0.0 && turned == 0.0 && across > 0.0 && (across - down).abs() < EVEN * across;
        self.even_stretch().filter(|_| level).map(|_| (across / self.0[8], Point::new(x / self.0[8], y / self.0[8])))
    }

    /// How many times larger to draw what's shown there, for it to be sharp. It goes in steps, so that zooming doesn't
    /// have to draw everything again for each frame.
    pub fn detail(&self, over: &Rect) -> f32 {
        if self.is_identity() {
            return 1.0;
        }
        let [across, down] = self.steps(over.center());
        let stretch = across.x.hypot(across.y).max(down.x.hypot(down.y));
        if !stretch.is_finite() || stretch <= 0.0 {
            return 1.0;
        }
        let step = (stretch.log2() * DETAILS - DETAIL_SLACK).ceil();
        (step / DETAILS).exp2().clamp(LEAST_DETAIL, MOST_DETAIL)
    }

    pub fn least_stretch(&self, over: &Rect) -> f32 {
        let least = |corner: Point| {
            let [across, down] = self.steps(corner);
            let area = (across.x * down.y - across.y * down.x).abs();
            let sum = across.x * across.x + across.y * across.y + down.x * down.x + down.y * down.y;
            let most = ((sum + (sum * sum - 4.0 * area * area).max(0.0).sqrt()) * 0.5).sqrt();
            area / most.max(NEAREST)
        };
        corners(over).map(least).into_iter().fold(f32::INFINITY, f32::min).max(FLATTEST)
    }

    pub fn bounds(&self, of: &Rect) -> Option<Rect> {
        let mut shown = Vec::with_capacity(4);
        for corner in corners(of) {
            shown.push(self.apply(corner)?);
        }
        let least = |pick: fn(&Point) -> f32| shown.iter().map(pick).fold(f32::INFINITY, f32::min);
        let most = |pick: fn(&Point) -> f32| shown.iter().map(pick).fold(f32::NEG_INFINITY, f32::max);
        let (left, top) = (least(|point| point.x), least(|point| point.y));
        Some(Rect::new(left, top, most(|point| point.x) - left, most(|point| point.y) - top))
    }

    pub fn is_identity(&self) -> bool {
        *self == Projection::IDENTITY
    }
}

pub fn corners(of: &Rect) -> [Point; 4] {
    [
        Point::new(of.x, of.y),
        Point::new(of.right(), of.y),
        Point::new(of.right(), of.bottom()),
        Point::new(of.x, of.bottom()),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn([f32; 4]);

impl Default for Turn {
    fn default() -> Turn {
        Turn::NONE
    }
}

impl Turn {
    pub const NONE: Turn = Turn([0.0, 0.0, 0.0, 1.0]);

    fn about(axis: usize, radians: f32) -> Turn {
        let (sin, cos) = (radians * 0.5).sin_cos();
        let mut parts = [0.0, 0.0, 0.0, cos];
        parts[axis] = sin;
        Turn(parts)
    }

    pub fn across(radians: f32) -> Turn {
        Turn::about(1, radians)
    }

    pub fn down(radians: f32) -> Turn {
        Turn::about(0, -radians)
    }

    pub fn round(radians: f32) -> Turn {
        Turn::about(2, radians)
    }

    pub fn then(self, next: Turn) -> Turn {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (next.0, self.0);
        Turn([
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ])
        .even()
    }

    pub fn back(self) -> Turn {
        let [x, y, z, w] = self.0;
        Turn([-x, -y, -z, w])
    }

    pub fn toward(self, other: Turn, part: f32) -> Turn {
        let along: f32 = self.0.iter().zip(other.0).map(|(one, two)| one * two).sum();
        let sign = if along < 0.0 { -1.0 } else { 1.0 };
        let angle = along.abs().min(1.0).acos();
        let (left, right) = match angle.sin() {
            sin if sin < 1e-4 => (1.0 - part, part),
            sin => (((1.0 - part) * angle).sin() / sin, (part * angle).sin() / sin),
        };
        Turn(from_fn(|at| self.0[at] * left + other.0[at] * right * sign)).even()
    }

    fn even(self) -> Turn {
        let length = self.0.iter().map(|part| part * part).sum::<f32>().sqrt().max(1e-12);
        Turn(self.0.map(|part| part / length))
    }

    pub fn apply(self, at: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.0;
        let cross = |one: [f32; 3], two: [f32; 3]| {
            [one[1] * two[2] - one[2] * two[1], one[2] * two[0] - one[0] * two[2], one[0] * two[1] - one[1] * two[0]]
        };
        let axis = [x, y, z];
        let once = cross(axis, at).map(|part| part * 2.0);
        let twice = cross(axis, once);
        from_fn(|part| at[part] + w * once[part] + twice[part])
    }
}
