use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use guipui::component::Cx;
use guipui::element::{Element, MotionInput, column, stack};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::Point;
use guipui::paint::projection::Turn;
use guipui::paint::{Paint, Pose, Transform};
use guipui_macros::component;

const DRAG: f32 = 2.2;
const PULL: f32 = 7.0;
const STILL: f32 = 0.02;
const LONGEST_FRAME: f32 = 0.1;

struct Turning {
    turn: Turn,
    target: Option<Turn>,
    speed: Point,
    dragged: Point,
    held: Option<Point>,
    seen: Option<f32>,
}

/// A turn that follows a drag, keeps going when it's thrown, and can be sent to another. Read from inside
/// `.motion(..)`, so moving renders nothing again. Clones share it.
#[derive(Clone)]
pub struct Spin(Arc<Mutex<Turning>>);

impl Spin {
    pub fn new(turn: Turn) -> Spin {
        let (speed, dragged) = (Point::ZERO, Point::ZERO);
        Spin(Arc::new(Mutex::new(Turning { turn, target: None, speed, dragged, held: None, seen: None })))
    }

    fn turning(&self) -> MutexGuard<'_, Turning> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn send(&self, to: Turn) {
        let mut turning = self.turning();
        (turning.target, turning.speed, turning.seen) = (Some(to), Point::ZERO, None);
    }

    pub fn hold(&self, at: Point) {
        let mut turning = self.turning();
        (turning.target, turning.speed, turning.held, turning.seen) = (None, Point::ZERO, Some(at), None);
    }

    pub fn drag(&self, to: Point, pace: f32) {
        let mut turning = self.turning();
        let Some(from) = turning.held.replace(to) else { return };
        let by = Point::new((to.x - from.x) * pace, (to.y - from.y) * pace);
        turning.turn = turning.turn.then(Turn::across(by.x)).then(Turn::down(by.y));
        turning.dragged = turning.dragged + by;
    }

    pub fn let_go(&self) {
        self.turning().held = None;
    }

    pub fn at(&self, time: f32) -> (Turn, bool) {
        let mut turning = self.turning();
        let passed = (time - turning.seen.unwrap_or(time)).clamp(0.0, LONGEST_FRAME);
        turning.seen = Some(time);
        if passed > 0.0 {
            if turning.held.is_some() {
                let (now, before) = (turning.dragged, turning.speed);
                turning.speed = Point::new((now.x / passed + before.x) * 0.5, (now.y / passed + before.y) * 0.5);
                turning.dragged = Point::ZERO;
            } else if let Some(target) = turning.target {
                turning.turn = turning.turn.toward(target, 1.0 - (-passed * PULL).exp());
                let [_, _, left] = turning.turn.then(target.back()).apply([0.0, 0.0, 1.0]);
                let [_, tilted, _] = turning.turn.then(target.back()).apply([0.0, 1.0, 0.0]);
                if left.min(tilted) > 0.999_99 {
                    (turning.turn, turning.target) = (target, None);
                }
            } else {
                let speed = turning.speed;
                turning.turn = turning.turn.then(Turn::across(speed.x * passed)).then(Turn::down(speed.y * passed));
                let kept = (-passed * DRAG).exp();
                turning.speed = Point::new(speed.x * kept, speed.y * kept);
                if speed.x.abs().max(speed.y.abs()) < STILL {
                    turning.speed = Point::ZERO;
                }
            }
        }
        let still = turning.held.is_none() && turning.target.is_none() && turning.speed == Point::ZERO;
        (turning.turn, still)
    }
}

impl Default for Spin {
    fn default() -> Spin {
        Spin::new(Turn::NONE)
    }
}

impl PartialEq for Spin {
    fn eq(&self, other: &Spin) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

const NAMES: [&str; 6] = ["front", "right", "back", "left", "top", "bottom"];

fn sides() -> [Turn; 6] {
    [
        Turn::NONE,
        Turn::across(FRAC_PI_2),
        Turn::across(PI),
        Turn::across(-FRAC_PI_2),
        Turn::down(-FRAC_PI_2),
        Turn::down(FRAC_PI_2),
    ]
}

pub fn facing(side: usize) -> Turn {
    sides()[side].back().then(Turn::across(-0.35)).then(Turn::down(0.3))
}

#[component]
pub fn cube<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    size: f32,
    spin: Spin,
    paint: Paint,
    children: Vec<Element<M>>,
) -> Element<M> {
    // Drawing starts when this changes, and goes on by itself for as long as the cube is held or moving.
    let grab = cx.state("grabbed", || false).setter();
    let held = spin.clone();
    // Across the cube's whole width is half a turn, so its front keeps up with the pointer.
    let pace = 2.0 / size;
    let follow = move |event: &PointerEvent| match event.phase {
        PointerPhase::Down => {
            held.hold(event.position);
            Some(grab.set(true))
        }
        PointerPhase::Move => {
            held.drag(event.position, pace);
            None
        }
        PointerPhase::Up => {
            held.let_go();
            Some(grab.set(false))
        }
    };
    let placed = children.into_iter().zip(sides()).zip(NAMES).map(|((shown, side), key)| {
        let spin = spin.clone();
        let moved = move |input: &MotionInput| {
            let (turn, settled) = spin.at(input.time);
            let turn = side.then(turn);
            let transform =
                Transform { turn, lift: size * 0.5, distance: size * 4.0, one_sided: true, ..Transform::default() };
            Pose { transform, settled }
        };
        column().key(key).size(size, size).paint(paint).clip().child(shown.expand(1)).motion(moved)
    });
    let room = size * 1.8;
    column()
        .key(name)
        .size(room, room)
        .pad((room - size) * 0.5)
        .on_pointer(follow)
        .child(stack().size(size, size).children(placed))
}

#[cfg(test)]
mod tests {
    use guipui::geometry::Point;
    use guipui::paint::projection::Turn;

    use super::{Spin, facing};

    fn rest(spin: &Spin, from: f32) -> Turn {
        for frame in 0..1200 {
            let (turn, still) = spin.at(from + frame as f32 / 60.0);
            if still && frame > 1 {
                return turn;
            }
        }
        panic!("it never came to rest");
    }

    #[test]
    fn it_goes_where_it_is_sent() {
        let spin = Spin::new(Turn::NONE);
        spin.send(facing(2));
        assert_eq!(rest(&spin, 3.0), facing(2));
    }

    #[test]
    fn it_keeps_going_when_thrown_and_stops_when_held_still() {
        let thrown = |pause: usize| {
            let spin = Spin::new(Turn::NONE);
            spin.hold(Point::ZERO);
            spin.at(0.0);
            for frame in 1..=10 {
                spin.drag(Point::new(frame as f32 * 5.0, 0.0), 0.01);
                spin.at(frame as f32 / 60.0);
            }
            for frame in 0..pause {
                spin.at((11 + frame) as f32 / 60.0);
            }
            spin.let_go();
            let let_go = spin.at(1.0).0.apply([0.0, 0.0, 1.0]);
            let rested = rest(&spin, 1.0).apply([0.0, 0.0, 1.0]);
            (let_go[2] - rested[2]).abs()
        };
        assert!(thrown(0) > 0.3);
        assert!(thrown(30) < 0.01);
    }
}
