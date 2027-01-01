//! Models put together in code from plain shapes.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Mat4, Vec2, Vec3, Vec4};
use guipui::paint::{Color, srgb_to_linear};

use crate::cover::Cover;
use crate::model::{Blend, Look};
use crate::vertex::{Finish, Vertex};

/// What something is made of. Begin with a colour, as in `Surface { glow: 1.0, ..Color::WHITE.into() }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// One that isn't solid lets what's behind it through.
    pub color: Color,
    /// How much of its colour it gives off itself.
    pub glow: f32,
    pub metal: f32,
    pub rough: f32,
    /// Shows its colour as it is, whatever the light.
    pub unlit: bool,
    /// Lets what's behind it through wherever its picture isn't solid, though its colour is.
    pub see_through: bool,
    /// Only adds its colour to what's behind it, as a beam of light does.
    pub adds: bool,
    /// Is there when it's seen from behind too.
    pub both_sides: bool,
}

impl From<Color> for Surface {
    fn from(color: Color) -> Surface {
        Surface {
            color,
            glow: 0.0,
            metal: 0.0,
            rough: 0.8,
            unlit: false,
            see_through: false,
            adds: false,
            both_sides: false,
        }
    }
}

impl Surface {
    fn vertex(&self, place: Vec3, normal: Vec3, shade: Vec4) -> Vertex {
        let Color { red, green, blue, alpha } = self.color;
        let color = Vec4::new(srgb_to_linear(red), srgb_to_linear(green), srgb_to_linear(blue), alpha) * shade;
        let finish = Finish { metal: self.metal, rough: self.rough, unlit: self.unlit, bumpy: false };
        Vertex::new(place, normal, color, color.truncate() * self.glow, finish)
    }

    fn look(&self) -> Look {
        let blend = match self {
            Surface { adds: true, .. } => Blend::Adds,
            _ if self.see_through || self.color.alpha < 1.0 => Blend::Through,
            _ => Blend::Solid,
        };
        Look { blend, both_sides: self.both_sides }
    }
}

/// A corner of triangles you've made yourself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub place: Vec3,
    /// Which way the surface faces there.
    pub normal: Vec3,
    /// As light (linear), and how solid. The surface's colour is multiplied by it, and it can be more than 1.
    pub shade: Vec4,
    /// Where on the picture it is, from its top left at 0 to its bottom right at 1.
    pub spot: Vec2,
}

impl Default for Corner {
    fn default() -> Corner {
        Corner { place: Vec3::ZERO, normal: Vec3::Y, shade: Vec4::ONE, spot: Vec2::ZERO }
    }
}

/// Shapes to make a model of, with `Model::from`. It can be made on any thread.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) looks: BTreeMap<Look, Vec<u32>>,
    pub(crate) picture: Option<Arc<Cover>>,
}

impl Mesh {
    /// Triangles of your own, three corners to each, anticlockwise from where they're seen.
    pub fn triangles(mut self, corners: &[Corner], indices: &[u32], surface: impl Into<Surface>) -> Mesh {
        let surface = surface.into();
        let first = self.vertices.len() as u32;
        let whole = |three: &&[u32; 3]| three.iter().all(|corner| (*corner as usize) < corners.len());
        let threes: Vec<[u32; 3]> = indices.as_chunks::<3>().0.iter().filter(whole).copied().collect();
        // Which way the picture's right and down go, for its bumps to lean the right way.
        let mut ways = vec![(Vec3::ZERO, Vec3::ZERO); corners.len()];
        for three in &threes {
            let [one, two, last] = three.map(|corner| corners[corner as usize]);
            let (side, other) = (two.place - one.place, last.place - one.place);
            let (across, along) = (two.spot - one.spot, last.spot - one.spot);
            let turned = across.perp_dot(along);
            if turned != 0.0 {
                let right = (side * along.y - other * across.y) / turned;
                let down = (other * across.x - side * along.x) / turned;
                three.iter().for_each(|corner| {
                    let way = &mut ways[*corner as usize];
                    *way = (way.0 + right, way.1 + down);
                });
            }
        }
        self.vertices.extend(corners.iter().zip(&ways).map(|(corner, (right, down))| {
            let mut vertex = surface.vertex(corner.place, corner.normal, corner.shade);
            vertex.spot = corner.spot.to_array();
            let flat = right.reject_from_normalized(corner.normal.normalize_or(Vec3::Y)).normalize_or(Vec3::ZERO);
            vertex.set_across(flat.extend(if corner.normal.cross(flat).dot(*down) < 0.0 { -1.0 } else { 1.0 }));
            vertex
        }));
        let indices = self.looks.entry(surface.look()).or_default();
        indices.extend(threes.into_iter().flatten().map(|corner| corner + first));
        self
    }

    /// Puts a picture on all of it. A `face` with four corners shows all of the picture, from its bottom left.
    pub fn pictured(self, picture: &Arc<Cover>) -> Mesh {
        Mesh { picture: Some(picture.clone()), ..self }
    }

    /// The edges of a box between two opposite corners, this thick.
    pub fn frame(self, low: Vec3, high: Vec3, thick: f32, surface: impl Into<Surface>) -> Mesh {
        let surface = surface.into();
        let half = Vec3::splat(thick * 0.5);
        let edge = |mesh: Mesh, from: Vec3, to: Vec3| mesh.block(from - half, to + half, surface);
        [(false, false), (false, true), (true, false), (true, true)].into_iter().fold(self, |mesh, (one, two)| {
            let pick = |second: bool, axis: usize| if second { high[axis] } else { low[axis] };
            let mesh =
                edge(mesh, Vec3::new(low.x, pick(one, 1), pick(two, 2)), Vec3::new(high.x, pick(one, 1), pick(two, 2)));
            let mesh = edge(
                mesh,
                Vec3::new(pick(one, 0), low.y + thick, pick(two, 2)),
                Vec3::new(pick(one, 0), high.y - thick, pick(two, 2)),
            );
            edge(
                mesh,
                Vec3::new(pick(one, 0), pick(two, 1), low.z + thick),
                Vec3::new(pick(one, 0), pick(two, 1), high.z - thick),
            )
        })
    }

    /// A flat face with its corners in order, anticlockwise from where it's seen.
    pub fn face(self, corners: &[Vec3], surface: impl Into<Surface>) -> Mesh {
        let normal = match corners {
            [one, two, three, ..] => (*two - *one).cross(*three - *one).normalize_or(Vec3::Y),
            _ => return self,
        };
        self.smooth_face(corners, |_| normal, surface.into())
    }

    fn smooth_face(self, corners: &[Vec3], normal: impl Fn(Vec3) -> Vec3, surface: Surface) -> Mesh {
        const SPOTS: [Vec2; 4] = [Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::new(1.0, 0.0), Vec2::ZERO];
        let whole = corners.len() == SPOTS.len();
        let made = |(at, place): (usize, &Vec3)| {
            let spot = if whole { SPOTS[at] } else { Vec2::ZERO };
            Corner { place: *place, normal: normal(*place), shade: Vec4::ONE, spot }
        };
        let around: Vec<Corner> = corners.iter().enumerate().map(made).collect();
        let indices: Vec<u32> = (2..corners.len() as u32).flat_map(|corner| [0, corner - 1, corner]).collect();
        self.triangles(&around, &indices, surface)
    }

    /// A box between two opposite corners.
    pub fn block(self, low: Vec3, high: Vec3, surface: impl Into<Surface>) -> Mesh {
        let surface = surface.into();
        let at = |[right, top, front]: [bool; 3]| {
            Vec3::new(
                if right { high.x } else { low.x },
                if top { high.y } else { low.y },
                if front { high.z } else { low.z },
            )
        };
        let (no, yes) = (false, true);
        [
            [[no, no, yes], [yes, no, yes], [yes, yes, yes], [no, yes, yes]],
            [[yes, no, no], [no, no, no], [no, yes, no], [yes, yes, no]],
            [[yes, no, yes], [yes, no, no], [yes, yes, no], [yes, yes, yes]],
            [[no, no, no], [no, no, yes], [no, yes, yes], [no, yes, no]],
            [[no, yes, yes], [yes, yes, yes], [yes, yes, no], [no, yes, no]],
            [[no, no, no], [yes, no, no], [yes, no, yes], [no, no, yes]],
        ]
        .into_iter()
        .fold(self, |mesh, corners| mesh.face(&corners.map(at), surface))
    }

    /// Stands on `foot`, with so many flat sides. A top of 0 makes a cone.
    pub fn pillar(
        self,
        foot: Vec3,
        tall: f32,
        (below, above): (f32, f32),
        sides: u32,
        surface: impl Into<Surface>,
    ) -> Mesh {
        let surface = surface.into();
        let sides = sides.max(3);
        let ring = |side: u32, radius: f32, up: f32| {
            let angle = (side % sides) as f32 / sides as f32 * TAU;
            foot + Vec3::new(angle.sin() * radius, up, angle.cos() * radius)
        };
        let mut mesh = self;
        for side in 0..sides {
            let mut corners = vec![ring(side, below, 0.0), ring(side + 1, below, 0.0), ring(side + 1, above, tall)];
            if above > 0.0 {
                corners.push(ring(side, above, tall));
            }
            mesh = mesh.face(&corners, surface);
        }
        let top: Vec<Vec3> = (0..sides).map(|side| ring(side, above, tall)).collect();
        let bottom: Vec<Vec3> = (0..sides).rev().map(|side| ring(side, below, 0.0)).collect();
        let mesh = if above > 0.0 { mesh.face(&top, surface) } else { mesh };
        if below > 0.0 { mesh.face(&bottom, surface) } else { mesh }
    }

    /// Turned round its height on `foot`, as on a potter's wheel. `outline` goes up it, as how far out and how high.
    pub fn spun(self, foot: Vec3, outline: &[(f32, f32)], sides: u32, surface: impl Into<Surface>) -> Mesh {
        let surface = surface.into();
        let sides = sides.max(3);
        let at = |side: u32, (out, up): (f32, f32)| {
            let angle = (side % sides) as f32 / sides as f32 * TAU;
            foot + Vec3::new(angle.sin() * out, up, angle.cos() * out)
        };
        let mut mesh = self;
        for (below, above) in outline.iter().zip(outline.iter().skip(1)) {
            for side in 0..sides {
                let (left, right) = (at(side, *below), at(side + 1, *below));
                let (high_left, high_right) = (at(side, *above), at(side + 1, *above));
                mesh = match (below.0 > 0.0, above.0 > 0.0) {
                    (true, true) => mesh.face(&[left, right, high_right, high_left], surface),
                    (true, false) => mesh.face(&[left, right, high_left], surface),
                    (false, true) => mesh.face(&[left, high_right, high_left], surface),
                    (false, false) => mesh,
                };
            }
        }
        let ring = |end: (f32, f32)| (0..sides).map(move |side| at(side, end));
        if let Some(end) = outline.last().filter(|end| end.0 > 0.0) {
            mesh = mesh.face(&ring(*end).collect::<Vec<_>>(), surface);
        }
        if let Some(end) = outline.first().filter(|end| end.0 > 0.0) {
            mesh = mesh.face(&ring(*end).rev().collect::<Vec<_>>(), surface);
        }
        mesh
    }

    /// A surface of any shape with one picture over all of it, in this many pieces across and down. `place` says where each
    /// part of the picture goes, from its top left at 0 to its bottom right at 1, and its front is where that's the right
    /// way round.
    pub fn wrapped(self, across: u32, down: u32, surface: impl Into<Surface>, place: impl Fn(Vec2) -> Vec3) -> Mesh {
        const STEP: f32 = 1e-3;
        const BESIDE: f32 = 0.01;
        let (across, down) = (across.max(1), down.max(1));
        let slope = |spot: Vec2, way: Vec2| {
            let end = |step: f32| place((spot + way * step).clamp(Vec2::ZERO, Vec2::ONE));
            end(STEP) - end(-STEP)
        };
        let facing = |spot: Vec2| {
            let (along, beside) = (slope(spot, Vec2::Y), slope(spot, Vec2::X));
            let (least, out) = (STEP * (along.length_squared() + beside.length_squared()), along.cross(beside));
            (out.length() > least).then(|| out.normalize())
        };
        // Where it comes to a point, it faces as it does just beside that.
        let normal =
            |spot: Vec2| facing(spot).or_else(|| facing(spot.lerp(Vec2::splat(0.5), BESIDE))).unwrap_or(Vec3::Y);
        let spots = (0..=down).flat_map(|row| {
            (0..=across).map(move |column| Vec2::new(column as f32 / across as f32, row as f32 / down as f32))
        });
        let corner = |spot| Corner { place: place(spot), normal: normal(spot), shade: Vec4::ONE, spot };
        let corners: Vec<Corner> = spots.map(corner).collect();
        let wide = across + 1;
        let squares = (0..down).flat_map(|row| (0..across).map(move |column| row * wide + column));
        let threes = squares.flat_map(|at| [[at, at + wide, at + wide + 1], [at, at + wide + 1, at + 1]]);
        let there = |three: &[u32; 3]| {
            let [one, two, last] = three.map(|corner| corners[corner as usize].place);
            let (side, other) = (two - one, last - one);
            side.cross(other).length() > f32::EPSILON * (side.length_squared() + other.length_squared())
        };
        let indices: Vec<u32> = threes.filter(there).flatten().collect();
        self.triangles(&corners, &indices, surface)
    }

    pub fn ball(self, middle: Vec3, radius: f32, surface: impl Into<Surface>) -> Mesh {
        const ROUND: u32 = 24;
        const DOWN: u32 = 12;
        let surface = surface.into();
        let at = |around: u32, down: u32| {
            let (turn, tilt) = ((around % ROUND) as f32 / ROUND as f32 * TAU, down as f32 / DOWN as f32 * PI);
            middle + Vec3::new(turn.sin() * tilt.sin(), tilt.cos(), turn.cos() * tilt.sin()) * radius
        };
        let normal = |corner: Vec3| (corner - middle).normalize_or(Vec3::Y);
        let mut mesh = self;
        for (around, down) in (0..ROUND).flat_map(|around| (0..DOWN).map(move |down| (around, down))) {
            let corners = [at(around, down), at(around, down + 1), at(around + 1, down + 1), at(around + 1, down)];
            mesh = match down {
                0 => mesh.smooth_face(&corners[..3], normal, surface),
                _ if down == DOWN - 1 => mesh.smooth_face(&[corners[0], corners[1], corners[3]], normal, surface),
                _ => mesh.smooth_face(&corners, normal, surface),
            };
        }
        mesh
    }

    /// All of it so far, with the light going softly over every edge that bends by less than `angle`, in radians.
    pub fn smoothed(mut self, angle: f32) -> Mesh {
        const NEAR: f32 = 1e4;
        let spot = |vertex: &Vertex| vertex.position.map(|along| (along * NEAR).round() as i32);
        let mut meeting: HashMap<[i32; 3], Vec<Vec3>> = HashMap::new();
        for vertex in &self.vertices {
            let normals = meeting.entry(spot(vertex)).or_default();
            let normal = vertex.normal();
            // A face counts once, though it can come to a point with several of its corners.
            if normals.iter().all(|other| other.dot(normal) < 0.9999) {
                normals.push(normal);
            }
        }
        for vertex in &mut self.vertices {
            let own = vertex.normal();
            let alike = meeting[&spot(vertex)].iter().filter(|other| own.angle_between(**other) < angle);
            vertex.set_normal(alike.sum::<Vec3>().normalize_or(own));
        }
        self
    }

    /// All of it so far, moved, turned or stretched.
    pub fn moved(mut self, by: Mat4) -> Mesh {
        let upright = by.inverse().transpose();
        for vertex in &mut self.vertices {
            vertex.position = by.transform_point3(Vec3::from(vertex.position)).to_array();
            vertex.set_normal(upright.transform_vector3(vertex.normal()).normalize_or(Vec3::Y));
            let across = vertex.across();
            let turned = by.transform_vector3(across.truncate()).normalize_or(Vec3::ZERO);
            vertex.set_across(turned.extend(across.w * by.determinant().signum()));
        }
        if by.determinant() < 0.0 {
            for corners in self.looks.values_mut().flat_map(|indices| indices.as_chunks_mut::<3>().0) {
                corners.swap(1, 2);
            }
        }
        self
    }

    /// With the shapes of another. There's one picture to a mesh: this one's if it has one, and otherwise the other's.
    pub fn with(mut self, other: Mesh) -> Mesh {
        let first = self.vertices.len() as u32;
        self.vertices.extend(other.vertices);
        for (look, indices) in other.looks {
            self.looks.entry(look).or_default().extend(indices.into_iter().map(|index| index + first));
        }
        self.picture = self.picture.or(other.picture);
        self
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{PI, TAU};

    use glam::{Vec2, Vec3};
    use guipui::paint::Color;

    use super::Mesh;

    #[test]
    fn what_a_picture_is_wrapped_round_faces_out_everywhere() {
        let ball = Mesh::default().wrapped(24, 12, Color::WHITE, |spot: Vec2| {
            let (turn, tilt) = (spot.x * TAU, spot.y * PI);
            Vec3::new(turn.sin() * tilt.sin(), tilt.cos(), turn.cos() * tilt.sin())
        });
        for vertex in &ball.vertices {
            assert!(vertex.normal().dot(Vec3::from(vertex.position)) > 0.999, "{:?}", vertex.position);
        }
        let indices: Vec<u32> = ball.looks.values().flatten().copied().collect();
        // Those at the top and the bottom are one triangle and not two.
        assert_eq!(indices.len() / 3, 24 * 12 * 2 - 24 * 2);
        for three in indices.as_chunks::<3>().0 {
            let [one, two, last] = three.map(|corner| Vec3::from(ball.vertices[corner as usize].position));
            assert!((two - one).cross(last - one).dot(one + two + last) > 0.0);
        }
    }
}
