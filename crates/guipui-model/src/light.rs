//! What lights a scene, what hides it, and how shadows fall.

use glam::Vec3;
use guipui::paint::Color;

/// Light from very far away, all one way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// The way to it.
    pub toward: Vec3,
    pub color: Color,
    pub strength: f32,
    /// How far its light goes round what's rounded, from 0, as real light does, to 1, which is kinder to small figures.
    pub soft: f32,
}

impl Default for Sun {
    fn default() -> Sun {
        Sun { toward: Vec3::new(-0.45, 1.0, 0.55), color: Color::srgb(1.0, 0.982, 0.955), strength: 0.85, soft: 1.0 }
    }
}

/// The light there is everywhere, even in the shade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// What falls on things from above.
    pub above: Color,
    /// What the ground sends back up.
    pub below: Color,
    pub strength: f32,
}

impl Default for Sky {
    fn default() -> Sky {
        Sky { above: Color::srgb(0.682, 0.711, 0.767), below: Color::srgb(0.437, 0.411, 0.45), strength: 1.0 }
    }
}

/// A light at a place. It casts no shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub place: Vec3,
    pub color: Color,
    /// One unit away from it, and a quarter of that two away. 1 is about as bright as the usual sun.
    pub strength: f32,
    /// Nothing further than this is lit.
    pub reach: f32,
}

impl Default for Lamp {
    fn default() -> Lamp {
        Lamp { place: Vec3::ZERO, color: Color::WHITE, strength: 1.0, reach: 10.0 }
    }
}

/// What's far fades into this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    pub color: Color,
    /// How far away it begins.
    pub start: f32,
    /// From here on there's nothing else to see.
    pub end: f32,
}

impl Default for Fog {
    fn default() -> Fog {
        Fog { color: Color::srgb(0.75, 0.79, 0.84), start: 40.0, end: 120.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Shadows {
    None,
    /// Only on level ground this high, which needn't be drawn. They're sharp, and cost the least.
    Ground(f32),
    /// On everything there is.
    Everywhere(Reach),
}

/// How far from the camera shadows are seen. Those nearer are drawn finer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub near: f32,
    pub far: f32,
    /// Across the picture that each of the two is kept in.
    pub pixels: u32,
}

impl Default for Reach {
    fn default() -> Reach {
        Reach { near: 14.0, far: 56.0, pixels: 2048 }
    }
}
