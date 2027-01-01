//! A corner of anything that's drawn. What each part of it means goes by `kind`, as `shader.wgsl` says.

use bytemuck::{Pod, Zeroable};
use guipui::paint::Color;

pub const PICTURE: u32 = 0;
pub const BOX: u32 = 1;
pub const LINE: u32 = 2;
pub const SOLID: u32 = 3;
pub const ADDS: u32 = 4;
pub const SMOOTH: u32 = 8;
pub const UPRIGHT: u32 = 16;
pub const SOFT: u32 = 32;
pub const EDGED: u32 = 64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub place: [f32; 2],
    pub offset: [f32; 2],
    pub at: [f32; 2],
    pub shape: [f32; 4],
    pub color: [u8; 4],
    pub wash: [u8; 4],
    pub kind: u32,
}

impl Vertex {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Unorm8x4, 5 => Unorm8x4, 6 => Uint32
        ],
    };
}

pub fn bytes(color: Color) -> [u8; 4] {
    [color.red, color.green, color.blue, color.alpha].map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
}
