//! How a model stands at one moment.

use glam::{Mat4, Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub place: Vec3,
    pub turn: Quat,
    /// 0 hides it and all that hangs from it.
    pub size: Vec3,
}

impl Joint {
    pub const STILL: Joint = Joint { place: Vec3::ZERO, turn: Quat::IDENTITY, size: Vec3::ONE };

    pub fn matrix(&self) -> Mat4 {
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose {
    /// By the places `Model::joint` gives.
    pub joints: Vec<Joint>,
    /// How far each part that morphs is towards each of its other shapes.
    pub shapes: Vec<f32>,
}

impl Pose {
    pub fn toward(&self, other: &Pose, part: f32) -> Pose {
        let joints = self.joints.iter().zip(&other.joints).map(|(one, two)| one.toward(two, part)).collect();
        let shapes = self.shapes.iter().zip(&other.shapes).map(|(one, two)| one + (two - one) * part).collect();
        Pose { joints, shapes }
    }
}
