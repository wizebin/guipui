//! Display lists turned into vertex batches and an atlas, for any GPU renderer.

pub mod atlas;
pub mod mesh;

/// For either renderer: `#{MATERIAL_BIND_GROUP}` stands for the number of the group its bindings are in.
pub const SHADER: &str = include_str!("guipui.wgsl");
