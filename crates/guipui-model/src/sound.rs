//! Checks what a file says of its data before it's read, since the reader trusts it and panics when it's wrong.

use gltf::accessor::{Accessor, DataType, Dimensions};
use gltf::animation::Property;
use gltf::buffer::{Source, View};
use gltf::mesh::Semantic;

use crate::model::{MOST_BONES, Problem};

/// Of corners, or of moments in clips. A few bytes can claim any number.
const MOST_ITEMS: usize = 8_000_000;

const WHOLE: [DataType; 3] = [DataType::U8, DataType::U16, DataType::U32];
const SHORT: [DataType; 2] = [DataType::U8, DataType::U16];
const SHARES: [DataType; 3] = [DataType::U8, DataType::U16, DataType::F32];
const TURNS: [DataType; 5] = [DataType::I8, DataType::U8, DataType::I16, DataType::U16, DataType::F32];
const REAL: [DataType; 1] = [DataType::F32];

fn unreadable(why: &str) -> Problem {
    Problem::Unreadable(why.to_owned())
}

fn holds(view: &View, offset: usize, size: usize, count: usize, held: usize) -> bool {
    let stride = view.stride().unwrap_or(size);
    let ends = || stride.checked_mul(count.checked_sub(1)?)?.checked_add(offset)?.checked_add(size);
    let within = view.offset().checked_add(view.length()).is_some_and(|end| end <= held);
    matches!(view.buffer().source(), Source::Bin)
        && within
        && stride >= size
        && ends().is_some_and(|end| end <= view.length())
}

fn check(accessor: &Accessor, held: usize, kinds: &[DataType], shapes: &[Dimensions]) -> Result<usize, Problem> {
    let (size, count) = (accessor.size(), accessor.count());
    if !kinds.contains(&accessor.data_type()) || !shapes.contains(&accessor.dimensions()) {
        return Err(unreadable("some of its data is of the wrong kind"));
    }
    if count > MOST_ITEMS {
        return Err(unreadable("it's too large"));
    }
    let view = accessor.view().is_none_or(|view| holds(&view, accessor.offset(), size, count, held));
    let sparse = accessor.sparse().is_none_or(|sparse| {
        let (indices, values) = (sparse.indices(), sparse.values());
        holds(&indices.view(), indices.offset(), indices.index_type().size(), sparse.count(), held)
            && holds(&values.view(), values.offset(), size, sparse.count(), held)
    });
    if count == 0 || !view || !sparse {
        return Err(unreadable("some of its data isn't there"));
    }
    Ok(count)
}

/// The reader's own check looks these up before it has seen whether they're there.
pub fn check_places(file: &gltf::json::Root) -> Result<(), Problem> {
    let parts = || file.meshes.iter().flat_map(|mesh| &mesh.primitives);
    let mut places = parts().flat_map(|part| part.attributes.values());
    let shapes = parts().flat_map(|part| part.targets.iter().flatten());
    let mut moves = shapes.flat_map(|shape| [&shape.positions, &shape.normals, &shape.tangents]).flatten();
    let there = |place: usize| place < file.accessors.len();
    match places.all(|place| there(place.value())) && moves.all(|place| there(place.value())) {
        true => Ok(()),
        false => Err(unreadable("some of its data isn't there")),
    }
}

pub fn check_nodes<'file>(nodes: impl Iterator<Item = gltf::Node<'file>>, held: usize) -> Result<(), Problem> {
    let (mut corners, mut bones) = (0, 0);
    for node in nodes {
        let Some(mesh) = node.mesh() else { continue };
        bones += node.skin().map_or(1, |skin| skin.joints().count());
        if bones > MOST_BONES {
            return Err(Problem::TooManyBones(bones));
        }
        if let Some(inverses) = node.skin().and_then(|skin| skin.inverse_bind_matrices()) {
            check(&inverses, held, &REAL, &[Dimensions::Mat4])?;
        }
        for primitive in mesh.primitives().filter(|primitive| primitive.mode() == gltf::mesh::Mode::Triangles) {
            if let Some(indices) = primitive.indices() {
                corners += check(&indices, held, &WHOLE, &[Dimensions::Scalar])?;
            }
            for (meaning, accessor) in primitive.attributes() {
                corners += match meaning {
                    Semantic::Positions | Semantic::Normals => check(&accessor, held, &REAL, &[Dimensions::Vec3])?,
                    Semantic::Colors(0) => check(&accessor, held, &SHARES, &[Dimensions::Vec3, Dimensions::Vec4])?,
                    Semantic::Joints(0) => check(&accessor, held, &SHORT, &[Dimensions::Vec4])?,
                    Semantic::Weights(0) => check(&accessor, held, &SHARES, &[Dimensions::Vec4])?,
                    _ => 0,
                };
            }
            for shape in primitive.morph_targets() {
                for accessor in [shape.positions(), shape.normals()].into_iter().flatten() {
                    corners += check(&accessor, held, &REAL, &[Dimensions::Vec3])?;
                }
            }
            if corners > MOST_ITEMS {
                return Err(unreadable("it's too large"));
            }
        }
    }
    Ok(())
}

pub fn check_clips<'file>(clips: impl Iterator<Item = gltf::Animation<'file>>, held: usize) -> Result<(), Problem> {
    let mut moments = 0;
    for channel in clips.flat_map(|clip| clip.channels()) {
        let (kinds, shape) = match channel.target().property() {
            Property::Translation | Property::Scale => (&REAL[..], Dimensions::Vec3),
            Property::Rotation => (&TURNS[..], Dimensions::Vec4),
            Property::MorphTargetWeights => (&TURNS[..], Dimensions::Scalar),
        };
        moments += check(&channel.sampler().input(), held, &REAL, &[Dimensions::Scalar])?;
        moments += check(&channel.sampler().output(), held, kinds, &[shape])?;
        if moments > MOST_ITEMS {
            return Err(unreadable("it's too large"));
        }
    }
    Ok(())
}
