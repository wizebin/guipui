//! Fewer triangles for a model that's far away or only a shadow, with the corners it has already.

use std::collections::HashMap;

use glam::Vec3;

use crate::vertex::Vertex;

/// Corners in the same cube, so many of which are across the model, become one of them.
pub fn thinned(vertices: &[Vertex], places: &[Vec3], corners: &[u32], across: f32, only_shape: bool) -> Vec<u32> {
    let (low, high) = places
        .iter()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), place| (low.min(*place), high.max(*place)));
    let scale = across / (high - low).max_element().max(f32::EPSILON);
    let mut first: HashMap<([i32; 3], u8, u32), u32> = HashMap::new();
    let mut kept = |corner: u32| {
        let vertex = &vertices[corner as usize];
        let cube = ((places[corner as usize] - low) * scale).as_ivec3().to_array();
        // Something seen keeps its colours apart, and its sides, so an outline isn't lost in what it's round.
        let look = if only_shape {
            0
        } else {
            let sides = vertex.normal().cmpge(Vec3::ZERO).bitmask();
            let shade = (vertex.color() * 3.0).round().clamp(glam::Vec4::ZERO, glam::Vec4::splat(7.0)).as_uvec4();
            sides | shade.x << 3 | shade.y << 6 | shade.z << 9
        };
        *first.entry((cube, vertex.bones[0], look)).or_insert(corner)
    };
    let mut thin = Vec::new();
    for corners in corners.as_chunks::<3>().0 {
        let [one, two, three] = corners.map(&mut kept);
        if one != two && two != three && one != three {
            thin.extend([one, two, three]);
        }
    }
    thin
}
