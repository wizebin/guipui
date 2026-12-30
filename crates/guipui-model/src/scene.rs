//! What a `Stage` draws: models, where each stands, and where they're seen from.

use std::ptr;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use guipui::paint::Color;

use crate::light::{Fog, Lamp, Reach, Shadows, Sky, Sun};
use crate::model::Model;
use crate::pose::Pose;

/// Level ground can't be made square from beside it.
const FLATTEST: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Lens {
    /// What's further is smaller. How much it sees from top to bottom, in radians.
    Deep(f32),
    /// Everything is the same size however far it is. How much of the scene it sees from top to bottom.
    Flat(f32),
    /// As `Flat`, but level ground isn't squashed by looking at it from the side, so a square on it stays one, as on a
    /// board. How much of the ground it sees from top to bottom.
    Board(f32),
}

/// Where a scene is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    /// What's in the middle of the picture.
    pub toward: Vec3,
    /// Which way is up in it. Straight down needs something other than Y.
    pub up: Vec3,
    pub lens: Lens,
    /// Nothing nearer is drawn. The bigger it is, the better what's far is told apart.
    pub near: f32,
    pub far: f32,
}

impl Camera {
    pub fn new(eye: Vec3, toward: Vec3) -> Camera {
        Camera { eye, toward, up: Vec3::Y, lens: Lens::Deep(0.8), near: 0.1, far: 500.0 }
    }

    pub fn lens(self, lens: Lens) -> Camera {
        Camera { lens, ..self }
    }

    /// From the scene to a picture this many times as wide as it's tall, for drawing things of your own into it.
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        let seen = Mat4::look_at_rh(self.eye, self.toward, self.up);
        let flat = |tall: f32, squashed: f32| {
            let (across, up) = (tall * aspect * 0.5, tall * squashed * 0.5);
            Mat4::orthographic_rh(-across, across, -up, up, self.near, self.far)
        };
        let shaped = match self.lens {
            Lens::Deep(field) => Mat4::perspective_rh(field, aspect, self.near, self.far),
            Lens::Flat(tall) => flat(tall, 1.0),
            Lens::Board(tall) => {
                let down = (self.toward - self.eye).normalize_or(Vec3::NEG_Y).y.abs();
                flat(tall, down.max(FLATTEST))
            }
        };
        shaped * seen
    }

    /// The turn that has a model's front, its +Z, face this camera squarely, as for a picture that's always seen whole.
    pub fn facing(&self) -> Quat {
        let back = (self.eye - self.toward).normalize_or(Vec3::Z);
        let right = self.up.cross(back).normalize_or(Vec3::X);
        Quat::from_mat3(&Mat3::from_cols(right, back.cross(right), back))
    }

    /// How many pixels something this large takes at a place, in a picture this tall.
    pub(crate) fn pixels(&self, large: f32, place: Vec3, tall: f32) -> f32 {
        match self.lens {
            Lens::Deep(field) => large * tall * 0.5 / (field * 0.5).tan() / place.distance(self.eye).max(self.near),
            Lens::Flat(sees) | Lens::Board(sees) => large * tall / sees,
        }
    }

    /// Where a place in the scene is in a picture of this size, from its top left. None is behind the camera.
    pub fn on_screen(&self, place: Vec3, size: Vec2) -> Option<Vec2> {
        let at = self.matrix(size.x / size.y) * place.extend(1.0);
        (at.w > 0.0).then(|| Vec2::new(at.x / at.w * 0.5 + 0.5, 0.5 - at.y / at.w * 0.5) * size)
    }

    /// Where a line into the scene from a point of the picture starts, and which way it goes, as for finding what was
    /// pressed.
    pub fn ray(&self, point: Vec2, size: Vec2) -> (Vec3, Vec3) {
        let back = self.matrix(size.x / size.y).inverse();
        let at = Vec2::new(point.x / size.x * 2.0 - 1.0, 1.0 - point.y / size.y * 2.0);
        let start = back.project_point3(at.extend(0.0));
        (start, (back.project_point3(at.extend(1.0)) - start).normalize())
    }

    /// Where a point of the picture is on level ground this high. None is above the horizon.
    pub fn on_ground(&self, point: Vec2, size: Vec2, height: f32) -> Option<Vec3> {
        let (start, way) = self.ray(point, size);
        let away = (height - start.y) / way.y;
        (away.is_finite() && away > 0.0).then(|| start + way * away)
    }
}

/// A model somewhere in a scene. Any number can be of the same one, each in a pose of its own.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'scene> {
    pub model: &'scene Model,
    pub pose: &'scene Pose,
    pub place: Vec3,
    pub turn: Quat,
    pub size: Vec3,
    /// Its colours are multiplied by this. One that's see-through fades all of it.
    pub tint: Color,
    /// Its colours are turned to this one, by as much as it's solid: half white for a moment as something's hit.
    pub wash: Color,
    /// How many times as much light it gives off as its model does.
    pub glow: f32,
    pub shadow: bool,
    /// Off keeps it as it is however far away it is, as the sun is.
    pub fog: bool,
    /// Nothing of it above this height is drawn, as to see into a house. Where it's cut it shows a dark, flat inside.
    pub cut: Option<f32>,
    /// Shows its outline in this colour wherever something else hides it.
    pub outline: Option<Color>,
}

impl<'scene> Placed<'scene> {
    /// `model.rest()` is a pose for one that doesn't move.
    pub fn new(model: &'scene Model, pose: &'scene Pose) -> Placed<'scene> {
        let (place, turn, size) = (Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
        let (tint, wash) = (Color::WHITE, Color::TRANSPARENT);
        Placed {
            model,
            pose,
            place,
            turn,
            size,
            tint,
            wash,
            glow: 1.0,
            shadow: true,
            fog: true,
            cut: None,
            outline: None,
        }
    }

    pub fn at(self, place: Vec3) -> Placed<'scene> {
        Placed { place, ..self }
    }

    /// Round where it stands, in radians.
    pub fn turned(self, angle: f32) -> Placed<'scene> {
        Placed { turn: Quat::from_rotation_y(angle), ..self }
    }

    pub fn sized(self, size: f32) -> Placed<'scene> {
        Placed { size: Vec3::splat(size), ..self }
    }

    pub fn tinted(self, tint: Color) -> Placed<'scene> {
        Placed { tint, ..self }
    }

    pub fn washed(self, wash: Color) -> Placed<'scene> {
        Placed { wash, ..self }
    }

    pub fn glowing(self, glow: f32) -> Placed<'scene> {
        Placed { glow, ..self }
    }

    pub fn shadowless(self) -> Placed<'scene> {
        Placed { shadow: false, ..self }
    }

    pub fn fogless(self) -> Placed<'scene> {
        Placed { fog: false, ..self }
    }

    pub fn cut(self, height: f32) -> Placed<'scene> {
        Placed { cut: Some(height), ..self }
    }

    pub fn outlined(self, color: Color) -> Placed<'scene> {
        Placed { outline: Some(color), ..self }
    }

    pub(crate) fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.size, self.turn, self.place)
    }

    /// Half the size of a level box it's inside, which has the same middle as its ball.
    pub(crate) fn half_box(&self, whole: &Mat4, (_, reach): (Vec3, f32)) -> Vec3 {
        if !ptr::eq(self.pose, self.model.rest()) {
            return Vec3::splat(reach);
        }
        let (low, high) = self.model.bounds();
        Mat3::from_mat4(*whole).abs() * ((high - low) * 0.5)
    }

    /// The middle of a ball it's inside, by its matrix, and how far that reaches. A pose can go further than the model does at rest.
    pub(crate) fn ball(&self, whole: &Mat4) -> (Vec3, f32) {
        let (low, high) = self.model.bounds();
        let half = if ptr::eq(self.pose, self.model.rest()) { 0.5 } else { 1.0 };
        let reach = (high - low).length() * half * self.size.abs().max_element();
        (whole.transform_point3((low + high) * 0.5), reach)
    }
}

/// All there is to draw.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'scene> {
    pub camera: Camera,
    pub models: &'scene [Placed<'scene>],
    pub sun: Sun,
    pub sky: Sky,
    /// The 64 of these nearest to what the camera looks at are lit, and no more than 16 light any one model.
    pub lamps: &'scene [Lamp],
    pub fog: Option<Fog>,
    pub shadows: Shadows,
    pub background: Color,
}

impl<'scene> Scene<'scene> {
    pub fn new(camera: Camera, models: &'scene [Placed<'scene>]) -> Scene<'scene> {
        Scene {
            camera,
            models,
            sun: Sun::default(),
            sky: Sky::default(),
            lamps: &[],
            fog: None,
            shadows: Shadows::Everywhere(Reach::default()),
            background: Color::BLACK,
        }
    }
}
