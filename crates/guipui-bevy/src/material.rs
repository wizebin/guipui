//! The materials that draw an interface.

use bevy::asset::{Asset, Handle};
use bevy::image::Image;
use bevy::mesh::{Mesh, MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexFormat};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, BlendState, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dKey};

pub const SHADER: &str = "embedded://guipui_bevy/guipui.wgsl";

pub const LOCAL: MeshVertexAttribute = MeshVertexAttribute::new("GuipuiLocal", 0x7273_7801, VertexFormat::Float32x2);
pub const RECT: MeshVertexAttribute = MeshVertexAttribute::new("GuipuiRect", 0x7273_7802, VertexFormat::Float32x4);
pub const PARAMS: MeshVertexAttribute = MeshVertexAttribute::new("GuipuiParams", 0x7273_7803, VertexFormat::Float32x4);
/// A shape's premultiplied linear fill, or a texture's straight linear tint.
pub const FILL: MeshVertexAttribute = MeshVertexAttribute::new("GuipuiFill", 0x7273_7804, VertexFormat::Float32x4);
pub const BORDER_TOP: MeshVertexAttribute =
    MeshVertexAttribute::new("GuipuiBorderTop", 0x7273_7805, VertexFormat::Float32x4);
pub const BORDER_RIGHT: MeshVertexAttribute =
    MeshVertexAttribute::new("GuipuiBorderRight", 0x7273_7806, VertexFormat::Float32x4);
pub const BORDER_BOTTOM: MeshVertexAttribute =
    MeshVertexAttribute::new("GuipuiBorderBottom", 0x7273_7807, VertexFormat::Float32x4);
pub const BORDER_LEFT: MeshVertexAttribute =
    MeshVertexAttribute::new("GuipuiBorderLeft", 0x7273_7808, VertexFormat::Float32x4);
pub const UV: MeshVertexAttribute = MeshVertexAttribute::new("GuipuiUv", 0x7273_7809, VertexFormat::Float32x2);
pub const RADII: MeshVertexAttribute = MeshVertexAttribute::new("GuipuiRadii", 0x7273_780b, VertexFormat::Float32x4);
pub const CLIP: MeshVertexAttribute = MeshVertexAttribute::new("GuipuiClip", 0x7273_780a, VertexFormat::Float32x4);

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct GuipuiMaterial {
    #[texture(1)]
    #[sampler(2)]
    pub atlas: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    pub picture: Handle<Image>,
}

impl Material2d for GuipuiMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let attributes = [
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            LOCAL.at_shader_location(1),
            RECT.at_shader_location(2),
            PARAMS.at_shader_location(3),
            FILL.at_shader_location(4),
            BORDER_TOP.at_shader_location(5),
            BORDER_RIGHT.at_shader_location(6),
            BORDER_BOTTOM.at_shader_location(7),
            BORDER_LEFT.at_shader_location(8),
            UV.at_shader_location(9),
            CLIP.at_shader_location(10),
            RADII.at_shader_location(11),
        ];
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        descriptor.primitive.cull_mode = None;
        if let Some(fragment) = descriptor.fragment.as_mut() {
            for target in fragment.targets.iter_mut().flatten() {
                target.blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
            }
        }
        Ok(())
    }
}
