//! A model read from a `.glb` file.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::{fmt, ptr};

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use gltf::animation::Interpolation;
use gltf::animation::util::ReadOutputs;
use gltf::material::AlphaMode;
use guipui::geometry::Rect;
use guipui::paint::panel::Panel;
use guipui::paint::picture::Picture;
use guipui::paint::{Color, srgb_to_linear};

use crate::bent::Wrap;
use crate::cover::Cover;
use crate::mesh::Mesh;
use crate::pose::{Joint, Pose};
use crate::sound::{check_clips, check_nodes, check_places};
use crate::thin::thinned;
use crate::vertex::{Finish, Vertex};

/// A corner names those that hold it with a byte each.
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

/// Shapes are kept in a picture this wide, so there's an end to them.
pub(crate) const SHAPES_WIDE: u32 = 1024;
const MOST_SHAPES: usize = SHAPES_WIDE as usize * 2048;
/// Below this many triangles, a model is as simple as it needs to be.
const PLAIN: usize = 60;
/// How much of its surface a thinned one must keep. What loses more has thin parts, such as bars, that would be gone.
const KEPT: f32 = 0.95;
/// How many cells there are across a model that's far away, and one that's only a shadow, by how fine that is.
const FAR_CELLS: f32 = 22.0;
pub(crate) const SHADOW_CELLS: [f32; 2] = [36.0, 12.0];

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
    /// The place is among the pose's shapes, and not its joints.
    Shape,
}

#[derive(Clone, Debug)]
struct Track {
    place: usize,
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
    pub look: Look,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Blend {
    #[default]
    Solid,
    Through,
    Adds,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Look {
    pub blend: Blend,
    pub both_sides: bool,
}

/// The corners a node has of one material, by its name.
#[derive(Clone, Debug)]
struct Paint {
    name: String,
    node: usize,
    corners: Range<usize>,
    base: Vec4,
}

/// Triangles that shade others, and whether both of their sides do.
#[derive(Clone, Debug)]
pub(crate) struct Cast {
    pub indices: Range<u32>,
    pub both_sides: bool,
}

/// A flat part of a model that has all or some of its picture on it: where the picture's top left corner is, and how far it goes
/// across and down from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Flat {
    pub corner: Vec3,
    pub across: Vec3,
    pub down: Vec3,
    /// What it has of the picture.
    pub part: Rect,
    /// The picture is the wrong way round on its front.
    pub mirrored: bool,
    pub both_sides: bool,
}

/// What has more of them than this is taken to be round.
const MOST_FLAT: usize = 12;
/// How far apart the same place can come out from two triangles.
const ALIKE: f32 = 1e-3;

/// Which triangles to draw for a model that isn't seen well.
#[derive(Debug)]
pub(crate) struct Thin {
    pub indices: Vec<u32>,
    pub far: Vec<Piece>,
    pub casts: [Vec<Cast>; 2],
}

/// A model with the colours of its materials. Pictures on its surfaces aren't read from a file, which the log says of one
/// that has them.
#[derive(Clone, Debug)]
pub struct Model {
    pub(crate) id: u64,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) pieces: Vec<Piece>,
    pub(crate) picture: Option<Arc<Cover>>,
    /// For each corner that morphs, what it is among them and then how far its place and normal go for each.
    pub(crate) shapes: Vec<[f32; 4]>,
    /// None for one that's as simple as it needs to be, or was put together by hand.
    pub(crate) thin: Option<Arc<Thin>>,
    paints: Vec<Paint>,
    names: Vec<String>,
    rest: Pose,
    /// Its bones as it rests, which is how most of what's in a scene is.
    resting: OnceLock<Vec<Mat4>>,
    flat: OnceLock<Vec<Flat>>,
    wrap: OnceLock<Option<Arc<Wrap>>>,
    warned: OnceLock<()>,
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
        if file.images().len() > 0 {
            log::warn!("a model has pictures on its surfaces, which aren't read: it shows only their colours");
        }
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
        let (mut vertices, mut bones, mut paints) = (Vec::new(), Vec::new(), Vec::new());
        let mut looks: BTreeMap<Look, Vec<u32>> = BTreeMap::new();
        let (mut shapes, mut at_rest) = (vec![[0.0; 4]], Vec::new());
        let mut shapes_of = vec![0..0; count];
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
            let morphs = mesh.primitives().map(|primitive| primitive.morph_targets().count()).max().unwrap_or(0);
            let first_shape = at_rest.len();
            let given = node.weights().or(mesh.weights()).unwrap_or_default();
            at_rest.extend((0..morphs).map(|shape| given.get(shape).copied().unwrap_or(0.0)));
            shapes_of[node.index()] = first_shape..at_rest.len();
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
                let first = vertices.len();
                let rough = under_its_coat(&material, surface.roughness_factor());
                let finish = Finish { metal: surface.metallic_factor(), rough, ..Finish::default() };
                let moves: Vec<(Vec<Vec3>, Vec<Vec3>)> = reader
                    .read_morph_targets()
                    .map(|(places, normals, _)| {
                        let places = places.map(|places| places.map(Vec3::from).collect());
                        let normals = normals.map(|normals| normals.map(Vec3::from).collect());
                        (places.unwrap_or_default(), normals.unwrap_or_default())
                    })
                    .collect();
                for (place, position) in positions.iter().enumerate() {
                    let held = joints.get(place).zip(weights.get(place)).filter(|_| skinned);
                    let (joints, weights) = held.map_or(([0; 4], [1.0, 0.0, 0.0, 0.0]), |(one, two)| (*one, *two));
                    let color = base * colors.get(place).map_or(Vec4::ONE, |color| Vec4::from(*color));
                    let normal = normals.get(place).copied().unwrap_or(Vec3::Y);
                    let mut vertex = Vertex::new(*position, normal, color, glow, finish);
                    vertex.bones = joints.map(|joint| (first_bone + usize::from(joint)).min(MOST_BONES) as u8);
                    vertex.set_weights(weights);
                    if !moves.is_empty() && shapes.len() + moves.len() * 2 < MOST_SHAPES {
                        vertex.shapes = shapes.len() as u32;
                        shapes.push([moves.len() as f32, first_shape as f32, 0.0, 0.0]);
                        for (places, normals) in &moves {
                            let go = |moves: &[Vec3]| moves.get(place).copied().unwrap_or(Vec3::ZERO).extend(0.0);
                            shapes.extend([go(places).to_array(), go(normals).to_array()]);
                        }
                    }
                    vertices.push(vertex);
                }
                let name = material.name().unwrap_or_default().to_owned();
                paints.push(Paint { name, node: node.index(), corners: first..vertices.len(), base });
                let blend = if material.alpha_mode() == AlphaMode::Blend { Blend::Through } else { Blend::Solid };
                let kind = looks.entry(Look { blend, both_sides: material.double_sided() }).or_default();
                for corners in of_shape.as_chunks::<3>().0 {
                    let [one, two, three] = corners.map(|corner| corner + first as u32);
                    kind.extend(if mirrored { [one, three, two] } else { [one, two, three] });
                }
            }
        }
        let (indices, pieces) = joined(looks);
        if indices.iter().any(|index| *index as usize >= vertices.len()) {
            return Err(Problem::Unreadable("a triangle has a corner that isn't there".to_owned()));
        }
        let clips = file.animations().enumerate().map(|(place, clip)| {
            let tracks: Vec<Track> =
                clip.channels().flat_map(|channel| tracks_of(&channel, blob, &shapes_of)).collect();
            let seconds = tracks.iter().filter_map(|track| track.times.last()).copied().fold(0.0, f32::max);
            Clip { name: clip.name().map_or_else(|| format!("clip {place}"), str::to_owned), seconds, tracks }
        });
        let clips = clips.collect();
        let id = MADE.fetch_add(1, Ordering::Relaxed);
        let (low, high) = (Vec3::ZERO, Vec3::ZERO);
        // What each corner that morphs needs to find how far: the shapes come after the bones.
        for vertex in vertices.iter().filter(|vertex: &&Vertex| vertex.shapes > 0) {
            shapes[vertex.shapes as usize][2] = bones.len() as f32;
        }
        let names = file.nodes().map(|node| node.name().unwrap_or_default().to_owned()).collect();
        let rest = Pose { joints: rest, shapes: at_rest };
        let mut model = Model {
            id,
            vertices,
            indices,
            pieces,
            picture: None,
            shapes,
            thin: None,
            paints,
            names,
            rest,
            resting: OnceLock::new(),
            flat: OnceLock::new(),
            wrap: OnceLock::new(),
            warned: OnceLock::new(),
            parents,
            order,
            bones,
            clips,
            low,
            high,
        };
        if model.pieces.is_empty() {
            return Err(Problem::Empty);
        }
        (model.low, model.high) = model.bounds_in(&model.rest);
        model.thin = (model.triangles() >= PLAIN).then(|| Arc::new(model.thinned()));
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
    pub fn bounds_in(&self, pose: &Pose) -> (Vec3, Vec3) {
        around(self.places(pose))
    }

    fn places(&self, pose: &Pose) -> impl Iterator<Item = Vec3> {
        let bones = self.bones(pose);
        self.vertices.iter().map(move |vertex| {
            let position = Vec3::from(vertex.position);
            let held = vertex.bones.iter().zip(vertex.weights()).filter(|(_, weight)| *weight > 0.0);
            held.filter_map(|(bone, weight)| Some(bones.get(usize::from(*bone))?.transform_point3(position) * weight))
                .sum()
        })
    }

    /// Where a part is in a `Pose`, by the name it was given where the model was made.
    pub fn joint(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|known| known == name)
    }

    pub fn name_of(&self, joint: usize) -> Option<&str> {
        self.names.get(joint).map(String::as_str)
    }

    /// What a joint is inside of.
    pub fn parent(&self, joint: usize) -> Option<usize> {
        self.parents.get(joint).copied().flatten()
    }

    /// Where a joint is in the model as it stands in a pose, as for something held in a hand.
    pub fn place_of(&self, joint: usize, pose: &Pose) -> Option<Mat4> {
        globals(&pose.joints, &self.parents, &self.order).get(joint).copied()
    }

    /// The corners of the box round what moves with one joint and no other, as that joint sees it.
    pub fn bounds_of(&self, joint: usize) -> Option<(Vec3, Vec3)> {
        let own =
            |vertex: &&Vertex| self.bones.get(usize::from(vertex.bones[0])).is_some_and(|bone| bone.node == joint);
        let mut places = self.vertices.iter().filter(own).map(|vertex| Vec3::from(vertex.position)).peekable();
        places.peek()?;
        Some(around(places))
    }

    /// How it stands when no clip says otherwise.
    pub fn rest(&self) -> &Pose {
        &self.rest
    }

    /// As it stands, to be changed for good: a joint's `size` of 0 hides it, for one hat out of several. Clips keep it
    /// wherever they leave that joint alone.
    pub fn rest_mut(&mut self) -> &mut Pose {
        self.resting = OnceLock::new();
        self.flat = OnceLock::new();
        &mut self.rest
    }

    /// Another like it with some of its materials in other colours, by their names.
    pub fn painted(&self, colors: &[(&str, Color)]) -> Model {
        let mut model = Model { id: MADE.fetch_add(1, Ordering::Relaxed), ..self.clone() };
        for paint in &mut model.paints {
            let Some((_, color)) = colors.iter().find(|(name, _)| *name == paint.name) else { continue };
            let Color { red, green, blue, alpha } = *color;
            let next = Vec4::new(srgb_to_linear(red), srgb_to_linear(green), srgb_to_linear(blue), alpha);
            for vertex in &mut model.vertices[paint.corners.clone()] {
                // A corner's own colour is lost in a material that's black.
                let own = |place: usize| {
                    if paint.base[place] > 0.0 { vertex.color()[place] / paint.base[place] } else { 1.0 }
                };
                let color = Vec4::from([0, 1, 2, 3].map(own)) * next;
                vertex.set_color(color);
            }
            paint.base = next;
        }
        model
    }

    /// Another like it with only what `keep` says to, by the names of its parts, as for the hat someone wears out of
    /// all there are. What's inside of a part left out stays, unless that's left out as well.
    pub fn only(&self, keep: impl Fn(&str) -> bool) -> Model {
        let mut left_out = vec![false; self.vertices.len()];
        for paint in self.paints.iter().filter(|paint| !keep(&self.names[paint.node])) {
            left_out[paint.corners.clone()].fill(true);
        }
        let mut looks: BTreeMap<Look, Vec<u32>> = BTreeMap::new();
        for piece in &self.pieces {
            let corners = self.indices[piece.indices.start as usize..piece.indices.end as usize].as_chunks::<3>().0;
            let kept = corners.iter().filter(|corners| !left_out[corners[0] as usize]);
            looks.entry(piece.look).or_default().extend(kept.flatten());
        }
        let (indices, pieces) = joined(looks);
        let mut model = Model { id: MADE.fetch_add(1, Ordering::Relaxed), indices, pieces, thin: None, ..self.clone() };
        model.thin = (model.triangles() >= PLAIN).then(|| Arc::new(model.thinned()));
        model
    }

    pub fn pose(&self, clip: usize, time: f32) -> Pose {
        let mut pose = self.rest.clone();
        for track in self.clips.get(clip).iter().flat_map(|clip| &clip.tracks) {
            let Some(value) = track.at(time) else { continue };
            if track.part == Part::Shape {
                if let Some(shape) = pose.shapes.get_mut(track.place) {
                    *shape = value.x;
                }
                continue;
            }
            let Some(joint) = pose.joints.get_mut(track.place) else { continue };
            match track.part {
                Part::Place => joint.place = value.truncate(),
                Part::Turn => joint.turn = Quat::from_vec4(value).normalize(),
                Part::Size => joint.size = value.truncate(),
                Part::Shape => {}
            }
        }
        pose
    }

    pub(crate) fn bones(&self, pose: &Pose) -> Cow<'_, [Mat4]> {
        let made = |pose: &Pose| -> Vec<Mat4> {
            let globals = globals(&pose.joints, &self.parents, &self.order);
            let place = |bone: &Bone| globals.get(bone.node).copied().unwrap_or(Mat4::IDENTITY);
            self.bones.iter().map(|bone| place(bone) * bone.inverse).collect()
        };
        if ptr::eq(pose, &self.rest) {
            return Cow::Borrowed(self.resting.get_or_init(|| made(pose)));
        }
        Cow::Owned(made(pose))
    }

    /// Where its picture is, for one that's seen at rest. Nothing for one that's round or bent.
    pub(crate) fn flat(&self) -> &[Flat] {
        self.flat.get_or_init(|| {
            let mut found: Vec<Flat> = Vec::new();
            for Piece { indices, look } in &self.pieces {
                let corners = self.indices[indices.start as usize..indices.end as usize].as_chunks::<3>().0;
                for corners in corners {
                    let corners = corners.map(|corner| &self.vertices[corner as usize]);
                    let Some(flat) = flat_of(corners, look.both_sides) else { continue };
                    if let Some(same) = found.iter_mut().find(|other| other.is_like(&flat)) {
                        same.part = same.part.around(&flat.part);
                        continue;
                    }
                    if found.len() == MOST_FLAT {
                        return Vec::new();
                    }
                    found.push(flat);
                }
            }
            let whole = |flat: &Flat| [flat.part.width, flat.part.height].iter().all(|side| *side > 1.0 - ALIKE);
            if found.len() > 1 && !found.iter().all(whole) {
                return Vec::new();
            }
            found
        })
    }

    /// What its picture goes over, for one where that isn't flat.
    pub(crate) fn wrap(&self) -> Option<&Arc<Wrap>> {
        let threes = self.pieces.iter().flat_map(|Piece { indices, look }| {
            let corners = self.indices[indices.start as usize..indices.end as usize].as_chunks::<3>().0;
            corners.iter().map(|corners| (corners.map(|corner| &self.vertices[corner as usize]), look.both_sides))
        });
        self.wrap.get_or_init(|| Wrap::of(threes).map(Arc::new)).as_ref()
    }

    /// Says once that what's on it can't be pressed, if it's a panel.
    pub(crate) fn warn_of_copies(&self, shown: &Picture) {
        if Panel::of(shown).is_some() && self.warned.set(()).is_ok() {
            log::warn!("a model has a `Panel` on it in too many places for it to be pressed: see `Mesh::wrapped`");
        }
    }

    fn fewer(&self, places: &[Vec3], corners: &[u32], across: f32, only_shape: bool) -> Vec<u32> {
        let few = thinned(&self.vertices, places, corners, across, only_shape);
        if surface(places, &few) < surface(places, corners) * KEPT { corners.to_vec() } else { few }
    }

    /// What only adds light has no shadow.
    pub(crate) fn casts(&self) -> Vec<Cast> {
        let mut casts: Vec<Cast> = Vec::new();
        for Piece { indices, look } in self.pieces.iter().filter(|piece| piece.look.blend != Blend::Adds) {
            match casts.last_mut() {
                Some(last) if last.both_sides == look.both_sides && last.indices.end == indices.start => {
                    last.indices.end = indices.end;
                }
                _ => casts.push(Cast { indices: indices.clone(), both_sides: look.both_sides }),
            }
        }
        casts
    }

    fn thinned(&self) -> Thin {
        let places: Vec<Vec3> = self.places(&self.rest).collect();
        let (mut indices, mut far) = (Vec::new(), Vec::new());
        for piece in &self.pieces {
            let corners = &self.indices[piece.indices.start as usize..piece.indices.end as usize];
            let start = indices.len() as u32;
            indices.extend(self.fewer(&places, corners, FAR_CELLS, false));
            far.push(Piece { indices: start..indices.len() as u32, look: piece.look });
        }
        let whole = self.casts();
        let casts = SHADOW_CELLS.map(|cells| {
            let mut thin = |Cast { indices: whole, both_sides }: &Cast| {
                let corners = &self.indices[whole.start as usize..whole.end as usize];
                let start = indices.len() as u32;
                indices.extend(self.fewer(&places, corners, cells, true));
                Cast { indices: start..indices.len() as u32, both_sides: *both_sides }
            };
            whole.iter().map(&mut thin).collect()
        });
        Thin { indices, far, casts }
    }
}

impl Flat {
    fn is_like(&self, other: &Flat) -> bool {
        let near = (self.across.length() + self.down.length()) * ALIKE;
        let apart = [self.corner - other.corner, self.across - other.across, self.down - other.down];
        (self.both_sides, self.mirrored) == (other.both_sides, other.mirrored)
            && apart.iter().all(|apart| apart.length() <= near)
    }
}

fn flat_of(corners: [&Vertex; 3], both_sides: bool) -> Option<Flat> {
    let [first, second, third] = corners.map(|corner| (Vec3::from(corner.position), Vec2::from(corner.spot)));
    let (one, other) = (second.1 - first.1, third.1 - first.1);
    let area = one.perp_dot(other);
    if area.abs() < f32::EPSILON {
        return None;
    }
    let (along, beside) = (second.0 - first.0, third.0 - first.0);
    let across = (along * other.y - beside * one.y) / area;
    let down = (beside * one.x - along * other.x) / area;
    let (low, high) = (first.1.min(second.1).min(third.1), first.1.max(second.1).max(third.1));
    Some(Flat {
        corner: first.0 - across * first.1.x - down * first.1.y,
        across,
        down,
        part: Rect::new(low.x, low.y, high.x - low.x, high.y - low.y),
        mirrored: area > 0.0,
        both_sides,
    })
}

fn around(places: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    places.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), place| (low.min(place), high.max(place)))
}

/// How large all the triangles are together.
fn surface(places: &[Vec3], corners: &[u32]) -> f32 {
    let sides = corners.as_chunks::<3>().0.iter().map(|corners| corners.map(|corner| places[corner as usize]));
    sides.map(|[one, two, three]| (two - one).cross(three - one).length() * 0.5).sum()
}

fn joined(looks: BTreeMap<Look, Vec<u32>>) -> (Vec<u32>, Vec<Piece>) {
    let (mut indices, mut pieces) = (Vec::new(), Vec::new());
    for (look, corners) in looks.into_iter().filter(|(_, corners)| !corners.is_empty()) {
        let start = indices.len() as u32;
        indices.extend(corners);
        pieces.push(Piece { indices: start..indices.len() as u32, look });
    }
    (indices, pieces)
}

impl From<Mesh> for Model {
    fn from(mesh: Mesh) -> Model {
        let Mesh { mut vertices, looks, picture } = mesh;
        let bumpy = picture.as_ref().is_some_and(|picture| picture.bumps.is_some());
        vertices.iter_mut().for_each(|vertex| vertex.set_bumpy(bumpy));
        let (indices, pieces) = joined(looks);
        let (low, high) = around(vertices.iter().map(|vertex| Vec3::from(vertex.position)));
        let (low, high) = if vertices.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { (low, high) };
        Model {
            id: MADE.fetch_add(1, Ordering::Relaxed),
            vertices,
            indices,
            pieces,
            picture,
            shapes: Vec::new(),
            thin: None,
            paints: Vec::new(),
            names: vec![String::new()],
            rest: Pose { joints: vec![Joint::STILL], shapes: Vec::new() },
            resting: OnceLock::new(),
            flat: OnceLock::new(),
            wrap: OnceLock::new(),
            warned: OnceLock::new(),
            parents: vec![None],
            order: vec![0],
            bones: vec![Bone { node: 0, inverse: Mat4::IDENTITY }],
            clips: Vec::new(),
            low,
            high,
        }
    }
}

fn joint_of(node: &gltf::Node) -> Joint {
    let (place, turn, size) = node.transform().decomposed();
    Joint { place: Vec3::from(place), turn: Quat::from_array(turn).normalize(), size: Vec3::from(size) }
}

fn globals(pose: &[Joint], parents: &[Option<usize>], order: &[usize]) -> Vec<Mat4> {
    let mut globals = vec![Mat4::IDENTITY; parents.len()];
    for index in order {
        let outer = parents[*index].map_or(Mat4::IDENTITY, |parent| globals[parent]);
        globals[*index] = outer * pose.get(*index).unwrap_or(&Joint::STILL).matrix();
    }
    globals
}

/// A clear coat, as of varnish, is a second shine over the first. There's one shine here, which the coat sharpens.
fn under_its_coat(material: &gltf::Material, rough: f32) -> f32 {
    let Some(coat) = material.extension_value("KHR_materials_clearcoat") else { return rough };
    let part = |name| coat.get(name).and_then(|part| part.as_f64()).unwrap_or_default() as f32;
    let (strength, smooth) = (part("clearcoatFactor").clamp(0.0, 1.0), part("clearcoatRoughnessFactor"));
    rough + (smooth - rough).min(0.0) * strength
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

/// One for a joint, or one for each shape a part morphs towards.
fn tracks_of(channel: &gltf::animation::Channel, blob: &[u8], shapes_of: &[Range<usize>]) -> Vec<Track> {
    let reader = channel.reader(|_| Some(blob));
    let (Some(times), Some(values)) = (reader.read_inputs(), reader.read_outputs()) else { return Vec::new() };
    let times: Vec<f32> = times.collect();
    let node = channel.target().node().index();
    let curve = channel.sampler().interpolation();
    let (part, values) = match values {
        ReadOutputs::Translations(places) => (Part::Place, places.map(|place| Vec3::from(place).extend(0.0)).collect()),
        ReadOutputs::Rotations(turns) => (Part::Turn, turns.into_f32().map(Vec4::from).collect()),
        ReadOutputs::Scales(sizes) => (Part::Size, sizes.map(|size| Vec3::from(size).extend(0.0)).collect()),
        ReadOutputs::MorphTargetWeights(shares) => {
            let shares: Vec<f32> = shares.into_f32().collect();
            let shapes = shapes_of[node].clone();
            let each = |shape: usize| {
                let own = shares.iter().skip(shape - shapes.start).step_by(shapes.len());
                let values = own.map(|share| Vec4::splat(*share)).collect();
                Track { place: shape, part: Part::Shape, times: times.clone(), values, curve }
            };
            return shapes.clone().map(each).collect();
        }
    };
    vec![Track { place: node, part, times, values, curve }]
}
