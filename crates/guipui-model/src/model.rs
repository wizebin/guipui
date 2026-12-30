//! A model read from a `.glb` file.

use std::collections::HashSet;
use std::fmt;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3, Vec4};
use gltf::animation::Interpolation;
use gltf::animation::util::ReadOutputs;
use gltf::material::AlphaMode;

use crate::mesh::Mesh;
use crate::sound::{check_clips, check_nodes, check_places};

/// As many as fit in the smallest uniform buffer a browser may give. `model.wgsl` has room for the same.
pub const MOST_BONES: usize = 240;

static MADE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Unreadable(String),
    Empty,
    TooManyBones(usize),
}

impl fmt::Display for Problem {
    fn fmt(&self, words: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Problem::Unreadable(why) => write!(words, "the model can't be read: {why}"),
            Problem::Empty => write!(words, "there's nothing to draw in the model"),
            Problem::TooManyBones(count) => write!(words, "the model has {count} bones, and {MOST_BONES} is the most"),
        }
    }
}

impl std::error::Error for Problem {}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub bones: [u16; 4],
    pub weights: [f32; 4],
    pub glow: [f32; 3],
    pub finish: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub place: Vec3,
    pub turn: Quat,
    pub size: Vec3,
}

impl Joint {
    fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.size, self.turn, self.place)
    }

    pub fn toward(&self, other: &Joint, part: f32) -> Joint {
        Joint {
            place: self.place.lerp(other.place, part),
            turn: self.turn.slerp(other.turn, part),
            size: self.size.lerp(other.size, part),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Bone {
    node: usize,
    inverse: Mat4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Place,
    Turn,
    Size,
}

#[derive(Clone, Debug)]
struct Track {
    node: usize,
    part: Part,
    times: Vec<f32>,
    values: Vec<Vec4>,
    curve: Interpolation,
}

impl Track {
    fn at(&self, time: f32) -> Option<Vec4> {
        let after = self.times.partition_point(|start| *start <= time);
        let next = after.min(self.times.len().checked_sub(1)?);
        let before = after.saturating_sub(1);
        let long = self.times[next] - self.times[before];
        let part = if long > 0.0 { ((time - self.times[before]) / long).clamp(0.0, 1.0) } else { 0.0 };
        let blended = |one: Vec4, two: Vec4| match self.part {
            Part::Turn => Vec4::from(Quat::from_vec4(one).normalize().slerp(Quat::from_vec4(two).normalize(), part)),
            _ => one.lerp(two, part),
        };
        Some(match self.curve {
            Interpolation::Step => *self.values.get(before)?,
            Interpolation::Linear => blended(*self.values.get(before)?, *self.values.get(next)?),
            Interpolation::CubicSpline => {
                // Each has a tangent before it and another after.
                let (one, leaving) = (*self.values.get(before * 3 + 1)?, *self.values.get(before * 3 + 2)? * long);
                let (arriving, two) = (*self.values.get(next * 3)? * long, *self.values.get(next * 3 + 1)?);
                let (square, cube) = (part * part, part * part * part);
                one * (2.0 * cube - 3.0 * square + 1.0)
                    + leaving * (cube - 2.0 * square + part)
                    + two * (3.0 * square - 2.0 * cube)
                    + arriving * (cube - square)
            }
        })
    }
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub name: String,
    pub seconds: f32,
    tracks: Vec<Track>,
}

#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub indices: Range<u32>,
    pub blended: bool,
    pub both_sides: bool,
}

/// A model with the colours of its materials. Pictures on its surfaces and shapes it morphs between aren't read.
#[derive(Clone, Debug)]
pub struct Model {
    pub(crate) id: u64,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) pieces: Vec<Piece>,
    rest: Vec<Joint>,
    parents: Vec<Option<usize>>,
    order: Vec<usize>,
    bones: Vec<Bone>,
    clips: Vec<Clip>,
    low: Vec3,
    high: Vec3,
}

impl Model {
    /// Takes the bytes of a `.glb`, which has everything in one file.
    pub fn read(bytes: &[u8]) -> Result<Model, Problem> {
        let unreadable = |why: gltf::Error| Problem::Unreadable(why.to_string());
        let mut file = gltf::Gltf::from_slice_without_validation(bytes).map_err(unreadable)?;
        check_places(file.document.as_json())?;
        file.document = gltf::Document::from_json(file.document.into_json()).map_err(unreadable)?;
        let blob = file.blob.as_deref().unwrap_or_default();
        let data = |_: gltf::Buffer| Some(blob);
        let count = file.nodes().len();
        let mut parents = vec![None; count];
        let mut children = vec![Vec::new(); count];
        for node in file.nodes() {
            for child in node.children() {
                // A broken file can have a node in several, and the last has it.
                parents[child.index()] = Some(node.index());
                children[node.index()].push(child.index());
            }
        }
        let rest: Vec<Joint> = file.nodes().map(|node| joint_of(&node)).collect();
        let scene = file.default_scene().or_else(|| file.scenes().next()).ok_or(Problem::Empty)?;
        let mut reached = HashSet::new();
        let mut order: Vec<usize> = scene.nodes().map(|node| node.index()).collect();
        order.retain(|index| reached.insert(*index));
        let mut next = 0;
        while let Some(index) = order.get(next).copied() {
            next += 1;
            // A broken file can have a node inside itself.
            let inside = children[index].iter().copied();
            order.extend(inside.filter(|child| parents[*child] == Some(index) && reached.insert(*child)));
        }
        let drawn = || file.nodes().filter(|node| reached.contains(&node.index()));
        check_nodes(drawn(), blob.len())?;
        check_clips(file.animations(), blob.len())?;
        let globals = globals(&rest, &parents, &order);
        let (mut vertices, mut indices, mut bones) = (Vec::new(), Vec::new(), Vec::new());
        let mut kinds: [Vec<u32>; 4] = Default::default();
        for node in drawn() {
            let Some(mesh) = node.mesh() else { continue };
            let first_bone = bones.len();
            match node.skin() {
                Some(skin) => {
                    let inverses = skin.reader(data).read_inverse_bind_matrices();
                    let mut inverses = inverses.into_iter().flatten().map(|matrix| Mat4::from_cols_array_2d(&matrix));
                    bones.extend(
                        skin.joints().map(|joint| Bone {
                            node: joint.index(),
                            inverse: inverses.next().unwrap_or(Mat4::IDENTITY),
                        }),
                    );
                }
                None => bones.push(Bone { node: node.index(), inverse: Mat4::IDENTITY }),
            }
            let skinned = node.skin().is_some();
            let mirrored = !skinned && globals[node.index()].determinant() < 0.0;
            for primitive in mesh.primitives().filter(|primitive| primitive.mode() == gltf::mesh::Mode::Triangles) {
                let reader = primitive.reader(data);
                let Some(positions) = reader.read_positions() else { continue };
                let positions: Vec<Vec3> = positions.map(Vec3::from).collect();
                let of_shape: Vec<u32> = match reader.read_indices() {
                    Some(indices) => indices.into_u32().collect(),
                    None => (0..positions.len() as u32).collect(),
                };
                if of_shape.iter().any(|corner| *corner as usize >= positions.len()) {
                    return Err(Problem::Unreadable("some of its corners aren't there".to_owned()));
                }
                let normals = match reader.read_normals() {
                    Some(normals) => normals.map(Vec3::from).collect(),
                    None => normals_of(&positions, &of_shape),
                };
                let colors: Vec<[f32; 4]> =
                    reader.read_colors(0).map(|colors| colors.into_rgba_f32().collect()).unwrap_or_default();
                let joints: Vec<[u16; 4]> =
                    reader.read_joints(0).map(|joints| joints.into_u16().collect()).unwrap_or_default();
                let weights: Vec<[f32; 4]> =
                    reader.read_weights(0).map(|weights| weights.into_f32().collect()).unwrap_or_default();
                let material = primitive.material();
                let surface = material.pbr_metallic_roughness();
                let base = Vec4::from(surface.base_color_factor());
                let glow = Vec3::from(material.emissive_factor()) * material.emissive_strength().unwrap_or(1.0);
                let first = vertices.len() as u32;
                for (place, position) in positions.iter().enumerate() {
                    let held = joints.get(place).zip(weights.get(place)).filter(|_| skinned);
                    let (joints, weights) = held.map_or(([0; 4], [1.0, 0.0, 0.0, 0.0]), |(one, two)| (*one, *two));
                    let sum = weights.iter().sum::<f32>().max(f32::EPSILON);
                    let color = base * colors.get(place).map_or(Vec4::ONE, |color| Vec4::from(*color));
                    vertices.push(Vertex {
                        position: position.to_array(),
                        normal: normals.get(place).copied().unwrap_or(Vec3::Y).to_array(),
                        color: color.to_array(),
                        bones: joints.map(|joint| (first_bone + joint as usize).min(u16::MAX as usize) as u16),
                        weights: weights.map(|weight| weight / sum),
                        glow: glow.to_array(),
                        finish: [surface.metallic_factor(), surface.roughness_factor()],
                    });
                }
                let blended = material.alpha_mode() == AlphaMode::Blend;
                let kind = &mut kinds[usize::from(blended) * 2 + usize::from(material.double_sided())];
                for corners in of_shape.as_chunks::<3>().0 {
                    let [one, two, three] = corners.map(|corner| corner + first);
                    kind.extend(if mirrored { [one, three, two] } else { [one, two, three] });
                }
            }
        }
        let mut pieces = Vec::new();
        for (kind, corners) in kinds.into_iter().enumerate().filter(|(_, corners)| !corners.is_empty()) {
            let start = indices.len() as u32;
            indices.extend(corners);
            let indices = start..indices.len() as u32;
            pieces.push(Piece { indices, blended: kind >= 2, both_sides: kind % 2 == 1 });
        }
        if indices.iter().any(|index| *index as usize >= vertices.len()) {
            return Err(Problem::Unreadable("a triangle has a corner that isn't there".to_owned()));
        }
        let clips = file.animations().enumerate().map(|(place, clip)| {
            let tracks: Vec<Track> = clip.channels().filter_map(|channel| track_of(&channel, blob)).collect();
            let seconds = tracks.iter().filter_map(|track| track.times.last()).copied().fold(0.0, f32::max);
            Clip { name: clip.name().map_or_else(|| format!("clip {place}"), str::to_owned), seconds, tracks }
        });
        let clips = clips.collect();
        let id = MADE.fetch_add(1, Ordering::Relaxed);
        let (low, high) = (Vec3::ZERO, Vec3::ZERO);
        let mut model = Model { id, vertices, indices, pieces, rest, parents, order, bones, clips, low, high };
        if model.pieces.is_empty() {
            return Err(Problem::Empty);
        }
        (model.low, model.high) = model.reach(&model.bones(&model.rest));
        Ok(model)
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    pub fn find(&self, clip: &str) -> Option<usize> {
        self.clips.iter().position(|known| known.name == clip)
    }

    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn parts(&self) -> usize {
        self.bones.len()
    }

    /// The corners of the box round it, standing as it was made.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        (self.low, self.high)
    }

    /// As `bounds`, in a pose. Every corner is looked at, so not for each frame.
    pub fn bounds_in(&self, pose: &[Joint]) -> (Vec3, Vec3) {
        self.reach(&self.bones(pose))
    }

    pub fn rest(&self) -> &[Joint] {
        &self.rest
    }

    pub fn pose(&self, clip: usize, time: f32) -> Vec<Joint> {
        let mut pose = self.rest.clone();
        for track in self.clips.get(clip).iter().flat_map(|clip| &clip.tracks) {
            let (Some(value), Some(joint)) = (track.at(time), pose.get_mut(track.node)) else { continue };
            match track.part {
                Part::Place => joint.place = value.truncate(),
                Part::Turn => joint.turn = Quat::from_vec4(value).normalize(),
                Part::Size => joint.size = value.truncate(),
            }
        }
        pose
    }

    pub(crate) fn bones(&self, pose: &[Joint]) -> Vec<Mat4> {
        let globals = globals(pose, &self.parents, &self.order);
        self.bones.iter().map(|bone| globals[bone.node] * bone.inverse).collect()
    }

    pub(crate) fn reach(&self, bones: &[Mat4]) -> (Vec3, Vec3) {
        let mut corners = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for vertex in &self.vertices {
            let position = Vec3::from(vertex.position);
            let held = vertex.bones.iter().zip(vertex.weights).filter(|(_, weight)| *weight > 0.0);
            let at: Vec3 = held
                .filter_map(|(bone, weight)| Some(bones.get(*bone as usize)?.transform_point3(position) * weight))
                .sum();
            corners = (corners.0.min(at), corners.1.max(at));
        }
        corners
    }
}

impl From<Mesh> for Model {
    fn from(mesh: Mesh) -> Model {
        let Mesh { vertices, mut indices, see_through } = mesh;
        let solid = 0..indices.len() as u32;
        indices.extend(see_through);
        let clear = solid.end..indices.len() as u32;
        let pieces = [(solid, false), (clear, true)].into_iter().filter(|(indices, _)| !indices.is_empty());
        let pieces = pieces.map(|(indices, blended)| Piece { indices, blended, both_sides: false }).collect();
        let still = Joint { place: Vec3::ZERO, turn: Quat::IDENTITY, size: Vec3::ONE };
        let mut model = Model {
            id: MADE.fetch_add(1, Ordering::Relaxed),
            vertices,
            indices,
            pieces,
            rest: vec![still],
            parents: vec![None],
            order: vec![0],
            bones: vec![Bone { node: 0, inverse: Mat4::IDENTITY }],
            clips: Vec::new(),
            low: Vec3::ZERO,
            high: Vec3::ZERO,
        };
        if !model.vertices.is_empty() {
            (model.low, model.high) = model.reach(&[Mat4::IDENTITY]);
        }
        model
    }
}

fn joint_of(node: &gltf::Node) -> Joint {
    let (place, turn, size) = node.transform().decomposed();
    Joint { place: Vec3::from(place), turn: Quat::from_array(turn).normalize(), size: Vec3::from(size) }
}

fn globals(pose: &[Joint], parents: &[Option<usize>], order: &[usize]) -> Vec<Mat4> {
    let mut globals = vec![Mat4::IDENTITY; pose.len()];
    for index in order {
        let outer = parents[*index].map_or(Mat4::IDENTITY, |parent| globals[parent]);
        globals[*index] = outer * pose[*index].matrix();
    }
    globals
}

fn normals_of(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for corners in indices.as_chunks::<3>().0 {
        let [Some(one), Some(two), Some(three)] = corners.map(|corner| positions.get(corner as usize)) else {
            continue;
        };
        let facing = (*two - *one).cross(*three - *one);
        for corner in corners {
            normals[*corner as usize] += facing;
        }
    }
    normals.into_iter().map(|normal| normal.normalize_or(Vec3::Y)).collect()
}

fn track_of(channel: &gltf::animation::Channel, blob: &[u8]) -> Option<Track> {
    let reader = channel.reader(|_| Some(blob));
    let times: Vec<f32> = reader.read_inputs()?.collect();
    let (part, values) = match reader.read_outputs()? {
        ReadOutputs::Translations(places) => (Part::Place, places.map(|place| Vec3::from(place).extend(0.0)).collect()),
        ReadOutputs::Rotations(turns) => (Part::Turn, turns.into_f32().map(Vec4::from).collect()),
        ReadOutputs::Scales(sizes) => (Part::Size, sizes.map(|size| Vec3::from(size).extend(0.0)).collect()),
        ReadOutputs::MorphTargetWeights(_) => return None,
    };
    let curve = channel.sampler().interpolation();
    Some(Track { node: channel.target().node().index(), part, times, values, curve })
}
