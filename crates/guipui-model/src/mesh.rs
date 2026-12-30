//! Models put together in code from plain shapes.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec3};
use guipui::paint::{Color, srgb_to_linear};

use crate::model::Vertex;

/// What something is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub color: Color,
    /// How much of its colour it gives off itself.
    pub glow: f32,
    pub metal: f32,
    pub rough: f32,
}

impl From<Color> for Surface {
    fn from(color: Color) -> Surface {
        Surface { color, glow: 0.0, metal: 0.0, rough: 0.8 }
    }
}

/// Shapes to make a model of, with `Model::from`.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) see_through: Vec<u32>,
}

impl Mesh {
    /// A flat face with its corners in order, anticlockwise from where it's seen.
    pub fn face(self, corners: &[Vec3], surface: impl Into<Surface>) -> Mesh {
        let normal = match corners {
            [one, two, three, ..] => (*two - *one).cross(*three - *one).normalize_or(Vec3::Y),
            _ => return self,
        };
        self.smooth_face(corners, |_| normal, surface.into())
    }

    fn smooth_face(mut self, corners: &[Vec3], normal: impl Fn(Vec3) -> Vec3, surface: Surface) -> Mesh {
        let first = self.vertices.len() as u32;
        let Color { red, green, blue, alpha } = surface.color;
        let [red, green, blue] = [red, green, blue].map(srgb_to_linear);
        self.vertices.extend(corners.iter().map(|corner| Vertex {
            position: corner.to_array(),
            normal: normal(*corner).to_array(),
            color: [red, green, blue, alpha],
            bones: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0],
            glow: [red, green, blue].map(|channel| channel * surface.glow),
            finish: [surface.metal, surface.rough],
        }));
        let indices = if alpha < 1.0 { &mut self.see_through } else { &mut self.indices };
        indices.extend((2..corners.len() as u32).flat_map(|corner| [first, first + corner - 1, first + corner]));
        self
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
            let normal = Vec3::from(vertex.normal);
            // A face counts once, though it can come to a point with several of its corners.
            if normals.iter().all(|other| other.dot(normal) < 0.9999) {
                normals.push(normal);
            }
        }
        for vertex in &mut self.vertices {
            let own = Vec3::from(vertex.normal);
            let alike = meeting[&spot(vertex)].iter().filter(|other| own.angle_between(**other) < angle);
            vertex.normal = alike.sum::<Vec3>().normalize_or(own).to_array();
        }
        self
    }

    /// All of it so far, moved, turned or stretched.
    pub fn moved(mut self, by: Mat4) -> Mesh {
        let upright = by.inverse().transpose();
        for vertex in &mut self.vertices {
            vertex.position = by.transform_point3(Vec3::from(vertex.position)).to_array();
            vertex.normal = upright.transform_vector3(Vec3::from(vertex.normal)).normalize_or(Vec3::Y).to_array();
        }
        if by.determinant() < 0.0 {
            for corners in self.indices.as_chunks_mut::<3>().0.iter_mut().chain(self.see_through.as_chunks_mut::<3>().0)
            {
                corners.swap(1, 2);
            }
        }
        self
    }

    /// With the shapes of another.
    pub fn with(mut self, other: Mesh) -> Mesh {
        let first = self.vertices.len() as u32;
        self.vertices.extend(other.vertices);
        self.indices.extend(other.indices.into_iter().map(|index| index + first));
        self.see_through.extend(other.see_through.into_iter().map(|index| index + first));
        self
    }
}
