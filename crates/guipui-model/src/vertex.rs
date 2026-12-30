//! A corner as the GPU has it, packed small as a world has millions.

use bytemuck::{Pod, Zeroable};
use glam::{Vec3, Vec4};
use half::f16;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    normal: [i16; 4],
    across: [i8; 4],
    color: [f16; 4],
    glow: [f16; 4],
    finish: [u8; 4],
    pub spot: [f32; 2],
    pub bones: [u8; 4],
    weights: [u16; 4],
    /// Where in the model's shapes its own are, or 0.
    pub shapes: u32,
}

/// The rest of what a surface is, beyond its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Finish {
    pub metal: f32,
    pub rough: f32,
    pub unlit: bool,
    pub bumpy: bool,
}

fn whole(share: f32) -> u8 {
    (share.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Vertex {
    pub fn new(position: Vec3, normal: Vec3, color: Vec4, glow: Vec3, finish: Finish) -> Vertex {
        let mut vertex = Vertex {
            position: position.to_array(),
            normal: [0; 4],
            across: [0; 4],
            color: [f16::ZERO; 4],
            glow: glow.extend(0.0).to_array().map(f16::from_f32),
            finish: [whole(finish.metal), whole(finish.rough), whole(f32::from(finish.unlit)), 0],
            spot: [0.0; 2],
            bones: [0; 4],
            weights: [u16::MAX, 0, 0, 0],
            shapes: 0,
        };
        vertex.set_normal(normal);
        vertex.set_color(color);
        vertex.set_bumpy(finish.bumpy);
        vertex
    }

    pub fn normal(&self) -> Vec3 {
        let [across, up, along, _] = self.normal.map(|part| f32::from(part) / f32::from(i16::MAX));
        Vec3::new(across, up, along)
    }

    pub fn set_normal(&mut self, normal: Vec3) {
        self.normal = normal.extend(0.0).to_array().map(|part| (part * f32::from(i16::MAX)).round() as i16);
    }

    pub fn color(&self) -> Vec4 {
        Vec4::from(self.color.map(f16::to_f32))
    }

    pub fn set_color(&mut self, color: Vec4) {
        self.color = color.to_array().map(f16::from_f32);
    }

    /// Which way its picture's right is, and whether its down is on the other side than usual.
    pub fn across(&self) -> Vec4 {
        Vec4::from(self.across.map(|part| f32::from(part) / f32::from(i8::MAX)))
    }

    pub fn set_across(&mut self, across: Vec4) {
        self.across = across.to_array().map(|part| (part * f32::from(i8::MAX)).round() as i8);
    }

    pub fn set_bumpy(&mut self, bumpy: bool) {
        self.finish[3] = whole(f32::from(bumpy));
    }

    pub fn weights(&self) -> [f32; 4] {
        self.weights.map(|weight| f32::from(weight) / f32::from(u16::MAX))
    }

    pub fn set_weights(&mut self, weights: [f32; 4]) {
        let sum = weights.iter().sum::<f32>().max(f32::EPSILON);
        self.weights = weights.map(|weight| (weight / sum * f32::from(u16::MAX)).round() as u16);
    }
}
