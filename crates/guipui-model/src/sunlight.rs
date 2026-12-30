//! What the sun sees, for shadows: a finer picture of what's near and a coarser one of what's further.

use glam::{Mat4, Vec3};

use crate::light::Reach;
use crate::scene::{Camera, Lens};

/// How much of a flat picture's width the finer one covers, at least.
const NEAR_SHARE: f32 = 0.35;

/// A box that the sun looks down.
#[derive(Clone, Copy, Debug)]
pub struct Beam {
    turned: Mat4,
    middle: Vec3,
    radius: f32,
    top: f32,
    /// How large a pixel is.
    pub texel: f32,
}

impl Beam {
    fn new((middle, radius): (Vec3, f32), sun: Vec3, pixels: u32) -> Beam {
        let up = if sun.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
        let turned = Mat4::look_to_rh(Vec3::ZERO, -sun, up);
        let texel = radius * 2.0 / pixels as f32;
        let middle = turned.transform_point3(middle);
        // By whole pixels, so that edges don't crawl as the camera moves.
        let middle = Vec3::new((middle.x / texel).floor() * texel, (middle.y / texel).floor() * texel, middle.z);
        Beam { turned, middle, radius, top: middle.z + radius, texel }
    }

    /// Makes room for a caster if its shadow could be seen here.
    pub fn takes(&mut self, (middle, reach): (Vec3, f32)) -> bool {
        let at = self.turned.transform_point3(middle);
        let beside = (at - self.middle).truncate().abs().max_element() - reach;
        let taken = beside < self.radius && at.z + reach > self.middle.z - self.radius;
        if taken {
            self.top = self.top.max(at.z + reach);
        }
        taken
    }

    pub fn matrix(&self) -> Mat4 {
        let Beam { middle, radius, top, .. } = *self;
        let flat = Mat4::orthographic_rh(
            middle.x - radius,
            middle.x + radius,
            middle.y - radius,
            middle.y + radius,
            -top,
            radius - middle.z,
        );
        flat * self.turned
    }
}

/// The nearer comes first.
pub fn beams(camera: &Camera, aspect: f32, reach: &Reach, sun: Vec3, pixels: u32) -> [Beam; 2] {
    let near = reach.near.min(reach.far);
    let balls = match camera.lens {
        Lens::Deep(field) => {
            [seen_between(camera, aspect, field, 0.0, near), seen_between(camera, aspect, field, near, reach.far)]
        }
        Lens::Flat(tall) | Lens::Board(tall) => {
            let down = (camera.toward - camera.eye).normalize_or(Vec3::NEG_Y).y.abs().max(0.2);
            let across = tall * 0.5 * aspect.hypot(1.0 / down);
            let far = across.min(reach.far);
            [(camera.toward, (far * NEAR_SHARE).max(near.min(far))), (camera.toward, far)]
        }
    };
    balls.map(|ball| Beam::new(ball, sun, pixels))
}

/// The smallest ball round what a camera sees from one distance to another. It's as large however the camera turns.
fn seen_between(camera: &Camera, aspect: f32, field: f32, from: f32, to: f32) -> (Vec3, f32) {
    let slope = (field * 0.5).tan() * aspect.hypot(1.0);
    let middle = ((from + to) * 0.5 * (1.0 + slope * slope)).min(to);
    let radius = (to - middle).hypot(to * slope);
    (camera.eye + (camera.toward - camera.eye).normalize_or(Vec3::NEG_Z) * middle, radius.max(1e-3))
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};

    use super::beams;
    use crate::light::Reach;
    use crate::scene::{Camera, Lens};

    #[test]
    fn everything_in_view_is_in_one_of_the_two() {
        let camera = Camera::new(Vec3::new(3.0, 8.0, 5.0), Vec3::new(9.0, 2.0, -4.0)).lens(Lens::Deep(1.2));
        let reach = Reach::default();
        let mut beams = beams(&camera, 1.6, &reach, Vec3::new(0.3, 0.8, 0.2).normalize(), 2048);
        let size = Vec2::new(160.0, 100.0);
        for x in [1.0, 80.0, 159.0] {
            for y in [1.0, 50.0, 99.0] {
                let (_, way) = camera.ray(Vec2::new(x, y), size);
                let straight = way.dot((camera.toward - camera.eye).normalize());
                for (beam, away) in [(0, 0.2), (0, reach.near * 0.99), (1, reach.near), (1, reach.far * 0.99)] {
                    let place = camera.eye + way * (away / straight);
                    let at = beams[beam].matrix().project_point3(place);
                    assert!(at.truncate().abs().max_element() < 1.0 && (0.0..1.0).contains(&at.z), "{at} at {away}");
                }
            }
        }
        let high = camera.toward + Vec3::Y * 300.0;
        assert!(!beams[0].takes((high, 1.0)), "beside where the sun looks");
    }
}
