//! Numbers that move by themselves, for reading inside `.motion(..)` without rendering anything again.
//!
//! A component keeps one with `cx.animated(name, start)`. Aim it while rendering, or `play` some [`Steps`] from
//! anything pressed, a timer or an effect.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::component::{Task, Update};
use crate::element::{MotionInput, Part};
use crate::geometry::{Point, Size};
use crate::paint::{Pose, Transform};
use crate::style::Number;
use crate::ui::layout::Place;

const STEP: f32 = 1.0 / 240.0;
const LONGEST_SPRING: f32 = 10.0;
const NEAR: f32 = 1.0e-3;
const SLOW: f32 = 1.0e-2;

/// How a spring moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    pub stiffness: f32,
    pub damping: f32,
}

impl Feel {
    pub const BOUNCY: Feel = Feel { stiffness: 230.0, damping: 19.0 };
    pub const SMOOTH: Feel = Feel { stiffness: 320.0, damping: 34.0 };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    Linear,
    /// Slow to start.
    In,
    /// Slow to stop.
    Out,
    #[default]
    InOut,
}

impl Curve {
    pub fn at(self, along: f32) -> f32 {
        let along = along.clamp(0.0, 1.0);
        match self {
            Curve::Linear => along,
            Curve::In => along.powi(3),
            Curve::Out => 1.0 - (1.0 - along).powi(3),
            Curve::InOut if along < 0.5 => 4.0 * along.powi(3),
            Curve::InOut => 1.0 - (2.0 - 2.0 * along).powi(3) / 2.0,
        }
    }
}

#[derive(Clone)]
enum Step {
    Spring(f32, Feel),
    Ease(f32, f32, Curve),
    Wait(f32),
    Then(Task),
}

/// What an `Animated` does, one after another.
#[derive(Clone, Default)]
pub struct Steps {
    steps: Vec<Step>,
    speed: Option<f32>,
    again: bool,
}

impl Steps {
    pub fn new() -> Steps {
        Steps::default()
    }

    fn with(mut self, step: Step) -> Steps {
        self.steps.push(step);
        self
    }

    /// Springs there, however fast it's already going.
    pub fn spring_to(self, target: impl Number, feel: Feel) -> Steps {
        self.with(Step::Spring(target.to_f32(), feel))
    }

    pub fn ease_to(self, target: impl Number, seconds: impl Number, curve: Curve) -> Steps {
        self.with(Step::Ease(target.to_f32(), seconds.to_f32(), curve))
    }

    pub fn wait(self, seconds: impl Number) -> Steps {
        self.with(Step::Wait(seconds.to_f32()))
    }

    /// Done once the steps before it have finished, which may be to `play` something else. Not done if anything else is
    /// played first, or the component goes.
    pub fn then(self, task: impl Into<Task>) -> Steps {
        self.with(Step::Then(task.into()))
    }

    /// How fast it sets off, in units a second, as when a finger lets go of it.
    pub fn from_speed(self, speed: impl Number) -> Steps {
        Steps { speed: Some(speed.to_f32()), ..self }
    }

    /// Over and over, until something else is played. Once only for somebody who asks for less motion.
    pub fn forever(self) -> Steps {
        Steps { again: true, ..self }
    }
}

struct Moving {
    value: f32,
    speed: f32,
    steps: Steps,
    place: usize,
    /// Into the step, and where the number was when that began.
    spent: f32,
    from: f32,
    aimed: Option<f32>,
    undrawn: bool,
}

impl Moving {
    fn running(&self) -> bool {
        self.place < self.steps.steps.len()
    }

    fn next(&mut self) {
        (self.place, self.spent, self.from) = (self.place + 1, 0.0, self.value);
    }

    fn play(&mut self, steps: Steps) {
        self.speed = steps.speed.unwrap_or(self.speed);
        (self.steps, self.place, self.spent, self.from) = (steps, 0, 0.0, self.value);
        (self.aimed, self.undrawn) = (None, true);
    }

    fn land(&mut self, target: f32) {
        (self.value, self.speed) = (target, 0.0);
        self.next();
    }

    /// Goes as far through one step as the time allows, and returns the time left.
    fn step(&mut self, step: &Step, left: f32, less_motion: bool, due: &mut Vec<Task>) -> f32 {
        match step {
            Step::Then(task) => {
                due.push(task.clone());
                self.next();
                left
            }
            Step::Wait(seconds) => {
                self.speed = 0.0;
                self.for_a_while(*seconds, left, |_, _| {})
            }
            Step::Spring(target, _) | Step::Ease(target, ..) if less_motion => {
                self.land(*target);
                left
            }
            Step::Ease(target, seconds, curve) => {
                let left = self.for_a_while(*seconds, left, |moving, along| {
                    moving.value = moving.from + (target - moving.from) * curve.at(along);
                });
                self.speed = 0.0;
                left
            }
            Step::Spring(target, feel) => self.spring(*target, *feel, left),
        }
    }

    fn for_a_while(&mut self, seconds: f32, left: f32, show: impl Fn(&mut Moving, f32)) -> f32 {
        let needed = (seconds - self.spent).max(0.0);
        if left < needed {
            self.spent += left;
            show(self, self.spent / seconds);
            return 0.0;
        }
        show(self, 1.0);
        self.next();
        left - needed
    }

    fn spring(&mut self, target: f32, feel: Feel, mut left: f32) -> f32 {
        while left > 0.0 {
            let step = left.min(STEP);
            left -= step;
            self.spent += step;
            self.speed += ((target - self.value) * feel.stiffness - self.speed * feel.damping) * step;
            self.value += self.speed * step;
            let rests = (target - self.value).abs() < NEAR && self.speed.abs() < SLOW;
            if rests || self.spent > LONGEST_SPRING || !self.value.is_finite() {
                self.land(target);
                return left;
            }
        }
        0.0
    }

    fn advance(&mut self, seconds: f32, less_motion: bool, due: &mut Vec<Task>) {
        let mut left = seconds;
        let mut round = None;
        while self.running() && left > 0.0 {
            let step = self.steps.steps[self.place].clone();
            left = self.step(&step, left, less_motion, due);
            // A round that takes no time would never end.
            if !self.running() && self.steps.again && !less_motion && round != Some(left) {
                round = Some(left);
                (self.place, self.spent, self.from) = (0, 0.0, self.value);
            }
        }
    }
}

/// For `.motion(..)`: from where one element was laid out, at 0, to where the element itself is, at 1, as a picture that grows
/// from its thumbnail. `own` is the `.place_in` of the element that has the motion, and `from` of the other.
///
/// It's stretched from the one's shape to the other's. What moves either isn't followed, so have the one that travels
/// outside of a page that's moving. If the other was never shown it's at its own place at once, so have it fade as well.
pub fn between(from: &Place, own: &Place) -> impl Fn(f32) -> Transform + Send + Sync + 'static + use<> {
    let (from, own) = (from.clone(), own.clone());
    move |along| {
        let (from, own) = (from.get(), own.get());
        if from.is_empty() || own.is_empty() {
            return Transform::NONE;
        }
        let part = |from: f32, own: f32| along + (1.0 - along) * from / own;
        Transform {
            origin: Point::ZERO,
            translate: Point::new(from.x - own.x, from.y - own.y) * (1.0 - along),
            scale: Point::new(part(from.width, own.width), part(from.height, own.height)),
            ..Transform::NONE
        }
    }
}

/// A number that moves by itself. Clones are the same number.
#[derive(Clone)]
pub struct Animated(Arc<Mutex<Moving>>);

impl PartialEq for Animated {
    fn eq(&self, other: &Animated) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Animated {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Animated({})", self.get())
    }
}

impl Animated {
    pub(crate) fn new(value: f32) -> Animated {
        Animated(Arc::new(Mutex::new(Moving {
            value,
            speed: 0.0,
            steps: Steps::default(),
            place: 0,
            spent: 0.0,
            from: value,
            aimed: None,
            undrawn: false,
        })))
    }

    fn moving(&self) -> MutexGuard<'_, Moving> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Where it is now. What's rendered from this isn't rendered again as it moves: read it inside `.motion(..)`.
    pub fn get(&self) -> f32 {
        self.moving().value
    }

    pub fn is_moving(&self) -> bool {
        self.moving().running()
    }

    /// Sets off for `target` unless that's where it was last aimed. For while rendering.
    pub fn aim(&self, target: impl Number, feel: Feel) {
        let target = target.to_f32();
        let mut moving = self.moving();
        let there = !moving.running() && moving.value == target;
        if moving.aimed != Some(target) && !there {
            moving.play(Steps::new().spring_to(target, feel));
        }
        moving.aimed = Some(target);
    }

    /// Puts it there at once. For while rendering.
    pub fn jump(&self, value: impl Number) {
        let mut moving = self.moving();
        moving.play(Steps::new());
        (moving.value, moving.speed) = (value.to_f32(), 0.0);
    }

    /// For a handler, a timer or an effect.
    pub fn set(&self, value: impl Number) -> Update {
        let (animated, value) = (self.clone(), value.to_f32());
        Update::new(move |_| animated.jump(value))
    }

    /// For a handler, a timer or an effect. Whatever it was doing, it does this instead.
    pub fn play(&self, steps: Steps) -> Update {
        let animated = self.clone();
        Update::new(move |_| animated.moving().play(steps.clone()))
    }

    /// For `.motion(..)`: how something looks with the number where it is.
    pub fn motion(
        &self,
        look: impl Fn(f32) -> Transform + Send + Sync + 'static,
    ) -> impl Fn(&MotionInput) -> Pose + Send + Sync + 'static {
        self.motion_sized(move |value, _| look(value))
    }

    /// As `motion`, for a look that depends on how large the element is, such as one that moves by its own width.
    pub fn motion_sized(
        &self,
        look: impl Fn(f32, Size) -> Transform + Send + Sync + 'static,
    ) -> impl Fn(&MotionInput) -> Pose + Send + Sync + 'static {
        let animated = self.clone();
        move |input| animated.posed(|value| look(value, input.size))
    }

    /// For `.motion_each(..)`: how each part of a text looks. `part.in_turn(value, 3.0)` has them come one after the
    /// other as the number goes from 0 to 1.
    pub fn motion_each(
        &self,
        look: impl Fn(f32, Part) -> Transform + Send + Sync + 'static,
    ) -> impl Fn(&MotionInput, Part) -> Pose + Send + Sync + 'static {
        let animated = self.clone();
        move |_, part| animated.posed(|value| look(value, part))
    }

    fn posed(&self, look: impl FnOnce(f32) -> Transform) -> Pose {
        let (value, settled) = {
            let moving = self.moving();
            (moving.value, !moving.running())
        };
        Pose { transform: look(value), settled }
    }

    pub(crate) fn advance(&self, seconds: f32, less_motion: bool, due: &mut Vec<Task>) {
        let mut moving = self.moving();
        if moving.running() {
            moving.advance(seconds, less_motion, due);
            moving.undrawn = true;
        }
    }

    pub(crate) fn take_undrawn(&self) -> bool {
        std::mem::take(&mut self.moving().undrawn)
    }
}
