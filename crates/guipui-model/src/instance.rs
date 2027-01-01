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
    /// Whether fog hides it, and then whether its picture's colours have alpha multiplied in.
    flags: u32,
    glow: f32,
    cut: f32,
    lamps: [u8; LAMPS_EACH],
}

pub fn as_light(Color { red, green, blue, alpha }: Color) -> [f32; 4] {
    // White is what most things are tinted, and working it out takes a while.
    let light = |channel: f32| if channel == 1.0 { 1.0 } else { srgb_to_linear(channel) };
    [light(red), light(green), light(blue), alpha]
}

impl Instance {
    /// Its colours come as light.
    pub fn new(placed: &Placed, first_bone: u32, [tint, wash]: [[f32; 4]; 2], lamps: [u8; LAMPS_EACH]) -> Instance {
        let multiplied = placed.model.picture.as_ref().is_some_and(|picture| picture.shown.is_some());
        Instance {
            tint,
            wash,
            first_bone,
            flags: u32::from(placed.fog) | u32::from(multiplied) << 1,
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

/// Which of the chosen ones light something inside a box, given by its middle and half its size: the closest if there
/// are too many.
pub fn lamps_on(lamps: &[Lamp], middle: Vec3, half: Vec3) -> [u8; LAMPS_EACH] {
    let square = |lamp: &Lamp| ((lamp.place - middle).abs() - half).max(Vec3::ZERO).length_squared();
    let mut near = [NO_LAMP; MOST_LAMPS];
    let mut count = 0;
    for (place, lamp) in lamps.iter().enumerate().take(MOST_LAMPS) {
        if square(lamp) < lamp.reach * lamp.reach {
            near[count] = place as u8;
            count += 1;
        }
    }
    if count > LAMPS_EACH {
        let away = |place: u8| {
            let lamp = &lamps[usize::from(place)];
            square(lamp).sqrt() - lamp.reach
        };
        near[..count].sort_by(|one, two| away(*one).total_cmp(&away(*two)));
    }
    let mut which = [NO_LAMP; LAMPS_EACH];
    which.copy_from_slice(&near[..LAMPS_EACH]);
    which
}
