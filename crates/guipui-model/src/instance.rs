//! What the GPU is told of each model placed in a scene.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use guipui::paint::{Color, srgb_to_linear};

use crate::light::Lamp;
use crate::scene::Placed;

/// As many as `model.wgsl` has room for.
pub const MOST_LAMPS: usize = 64;
const LAMPS_EACH: usize = 16;
const NO_LAMP: u8 = 255;
/// Higher than anything.
const UNCUT: f32 = 1e30;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    tint: [f32; 4],
    wash: [f32; 4],
    first_bone: u32,
    fog: u32,
    glow: f32,
    cut: f32,
    lamps: [u8; LAMPS_EACH],
}

pub fn as_light(Color { red, green, blue, alpha }: Color) -> [f32; 4] {
    [srgb_to_linear(red), srgb_to_linear(green), srgb_to_linear(blue), alpha]
}

impl Instance {
    pub fn new(placed: &Placed, first_bone: u32, wash: Color, lamps: [u8; LAMPS_EACH]) -> Instance {
        Instance {
            tint: as_light(placed.tint),
            wash: as_light(wash),
            first_bone,
            fog: u32::from(placed.fog),
            glow: placed.glow,
            cut: placed.cut.unwrap_or(UNCUT),
            lamps,
        }
    }
}

/// The lamps that light a scene, which are those nearest to a place.
pub fn chosen(lamps: &[Lamp], near: Vec3) -> Vec<Lamp> {
    let mut chosen: Vec<Lamp> = lamps.iter().filter(|lamp| lamp.reach > 0.0 && lamp.strength > 0.0).copied().collect();
    if chosen.len() > MOST_LAMPS {
        let away = |lamp: &Lamp| lamp.place.distance(near) - lamp.reach;
        chosen.sort_by(|one, two| away(one).total_cmp(&away(two)));
        chosen.truncate(MOST_LAMPS);
    }
    chosen
}

/// Which of the chosen ones light something inside this ball, the closest if there are too many.
pub fn lamps_on(lamps: &[Lamp], (middle, reach): (Vec3, f32)) -> [u8; LAMPS_EACH] {
    let away = |lamp: &Lamp| lamp.place.distance(middle) - lamp.reach;
    let mut near: Vec<(f32, u8)> = lamps
        .iter()
        .enumerate()
        .map(|(place, lamp)| (away(lamp), place as u8))
        .filter(|(away, _)| *away < reach)
        .collect();
    if near.len() > LAMPS_EACH {
        near.sort_by(|one, two| one.0.total_cmp(&two.0));
    }
    let mut which = [NO_LAMP; LAMPS_EACH];
    which.iter_mut().zip(near).for_each(|(slot, (_, lamp))| *slot = lamp);
    which
}
