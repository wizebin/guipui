use std::sync::{Arc, Mutex, MutexGuard};

use guipui::animation::Feel;

const STEP: f32 = 1.0 / 240.0;
const LONGEST_FRAME: f32 = 0.25;

struct Moving {
    value: f32,
    speed: f32,
    target: f32,
    seen: Option<f32>,
}

impl Moving {
    fn resting(&self) -> bool {
        self.value == self.target && self.speed == 0.0
    }
}

/// A number that springs towards its target inside `.motion(..)`, for what isn't kept by a component, which has
/// `cx.animated` for this. Clones share the same number.
#[derive(Clone)]
pub struct Spring {
    feel: Feel,
    moving: Arc<Mutex<Moving>>,
}

impl Spring {
    pub fn new(value: f32, feel: Feel) -> Spring {
        Spring { feel, moving: Arc::new(Mutex::new(Moving { value, speed: 0.0, target: value, seen: None })) }
    }

    fn moving(&self) -> MutexGuard<'_, Moving> {
        self.moving.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn aim(&self, target: f32) {
        let mut moving = self.moving();
        if moving.target != target {
            if moving.resting() {
                moving.seen = None;
            }
            moving.target = target;
        }
    }

    pub fn jump(&self, value: f32) {
        *self.moving() = Moving { value, speed: 0.0, target: value, seen: None };
    }

    pub fn at(&self, time: f32) -> (f32, bool) {
        let mut moving = self.moving();
        let mut left = (time - moving.seen.unwrap_or(time)).clamp(0.0, LONGEST_FRAME);
        moving.seen = Some(time);
        while left > 0.0 && !moving.resting() {
            let step = left.min(STEP);
            left -= step;
            let push = (moving.target - moving.value) * self.feel.stiffness - moving.speed * self.feel.damping;
            moving.speed += push * step;
            moving.value += moving.speed * step;
            if (moving.target - moving.value).abs() < 1.0e-3 && moving.speed.abs() < 1.0e-2 {
                (moving.value, moving.speed) = (moving.target, 0.0);
            }
        }
        (moving.value, moving.resting())
    }
}

#[cfg(test)]
mod tests {
    use guipui::animation::Feel;

    use super::Spring;

    fn settle(spring: &Spring, from: f32) -> (f32, f32) {
        let mut highest = f32::MIN;
        for frame in 0..240 {
            let (value, resting) = spring.at(from + frame as f32 / 60.0);
            highest = highest.max(value);
            if resting && frame > 0 {
                return (value, highest);
            }
        }
        panic!("it never came to rest");
    }

    #[test]
    fn it_overshoots_then_rests_on_its_target() {
        let spring = Spring::new(0.0, Feel::BOUNCY);
        spring.at(0.0);
        spring.aim(1.0);
        let (value, highest) = settle(&spring, 50.0);
        assert_eq!(value, 1.0);
        assert!(highest > 1.02 && highest < 1.3, "a little past it: {highest}");
    }

    #[test]
    fn the_frame_rate_does_not_change_where_it_is() {
        let at_rate = |rate: usize| {
            let spring = Spring::new(0.0, Feel::BOUNCY);
            spring.aim(1.0);
            (0..=rate / 5).fold(0.0, |_, frame| spring.at(frame as f32 / rate as f32).0)
        };
        assert!((at_rate(30) - at_rate(120)).abs() < 0.03);
    }

    #[test]
    fn a_new_target_midway_keeps_its_speed() {
        let spring = Spring::new(0.0, Feel::BOUNCY);
        spring.aim(1.0);
        let before = (0..6).fold(0.0, |_, frame| spring.at(frame as f32 / 60.0).0);
        spring.aim(-1.0);
        let after = spring.at(6.0 / 60.0).0;
        assert!(after > before, "it carries on for a moment before turning");
    }
}
