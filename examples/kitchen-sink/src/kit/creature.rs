use std::f32::consts::PI;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::image::ImageId;
use guipui_model::model::Model;
use guipui_model::player::Player;
use guipui_model::stage::{Stage, View};
use guipui_window::{VIEWPORT_FORMAT, Viewport, ViewportFrame};

pub const PICTURE: ImageId = ImageId(1);

/// A clip and what its button says.
pub type Move = (&'static str, &'static str);

pub struct Kind {
    pub name: &'static str,
    /// Played over and over.
    pub loops: [Move; 2],
    /// Played once, when pressed.
    pub trick: Move,
    pub file: &'static [u8],
}

pub const KINDS: [Kind; 3] = [
    Kind {
        name: "Slim",
        loops: [("Stand", "idle"), ("Walk", "walk")],
        trick: ("Tip hat", "tip_hat"),
        file: include_bytes!("../../assets/creatures/slim.glb"),
    },
    Kind {
        name: "Lima",
        loops: [("Rest", "idle"), ("Rake", "rake")],
        trick: ("Cheer", "cheer"),
        file: include_bytes!("../../assets/creatures/lima.glb"),
    },
    Kind {
        name: "Trine",
        loops: [("Hover", "idle"), ("Orbit", "orbit")],
        trick: ("Slingshot", "slingshot"),
        file: include_bytes!("../../assets/creatures/trine.glb"),
    },
];

const PACE: f32 = 0.011;
const DRAG: f32 = 3.0;
const STILL: f32 = 0.02;
const PRESS: f32 = 6.0;

struct Keeping {
    models: [Option<Arc<Model>>; KINDS.len()],
    shown: usize,
    player: Player,
    looping: &'static str,
    playing: bool,
    background: Color,
    turn: f32,
    tilt: f32,
    speed: Point,
    dragged: Point,
    held: Option<Point>,
    gone: f32,
    changed: bool,
}

/// The creature on show, shared between the page that says what it does and the viewport that draws it.
#[derive(Clone)]
pub struct Creature(Arc<Mutex<Keeping>>);

impl Default for Creature {
    fn default() -> Creature {
        Creature(Arc::new(Mutex::new(Keeping {
            models: Default::default(),
            shown: 0,
            player: Player::default(),
            looping: "",
            playing: true,
            background: Color::BLACK,
            // These were made facing away.
            turn: PI - 0.5,
            tilt: 0.25,
            speed: Point::ZERO,
            dragged: Point::ZERO,
            held: None,
            gone: 0.0,
            changed: true,
        })))
    }
}

impl PartialEq for Creature {
    fn eq(&self, other: &Creature) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Keeping {
    fn model(&mut self) -> Option<Arc<Model>> {
        let shown = self.shown;
        if self.models[shown].is_none() {
            self.models[shown] = Model::read(KINDS[shown].file).ok().map(Arc::new);
        }
        self.models[shown].clone()
    }

    fn step(&mut self, passed: f32) -> bool {
        let coasting = self.held.is_some() || self.speed != Point::ZERO;
        if self.held.is_some() && passed > 0.0 {
            let (now, before) = (self.dragged, self.speed);
            self.speed = Point::new((now.x / passed + before.x) * 0.5, (now.y / passed + before.y) * 0.5);
            self.dragged = Point::ZERO;
        } else if self.held.is_none() {
            self.look(Point::new(self.speed.x * passed, self.speed.y * passed));
            let kept = (-passed * DRAG).exp();
            self.speed = Point::new(self.speed.x * kept, self.speed.y * kept);
            if self.speed.x.abs().max(self.speed.y.abs()) < STILL {
                self.speed = Point::ZERO;
            }
        }
        if self.playing
            && let Some(model) = self.model()
        {
            self.player.advance(passed, &model);
        }
        self.playing || coasting
    }

    fn look(&mut self, by: Point) {
        self.turn -= by.x;
        self.tilt = (self.tilt + by.y).clamp(0.02, 1.3);
    }
}

impl Creature {
    fn keeping(&self) -> MutexGuard<'_, Keeping> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn show(&self, shown: usize, looping: &'static str, playing: bool, background: Color) {
        let mut keeping = self.keeping();
        let same = (keeping.shown, keeping.looping) == (shown, looping);
        if keeping.shown != shown {
            keeping.player = Player::default();
        }
        keeping.changed |= !same || keeping.background != background;
        (keeping.shown, keeping.looping, keeping.playing) = (shown, looping, playing);
        keeping.background = background;
        let clip = keeping.model().and_then(|model| model.find(looping));
        if let Some(clip) = clip.filter(|_| !same) {
            keeping.player.play(clip);
        }
    }

    pub fn perform(&self) {
        let mut keeping = self.keeping();
        let (_, trick) = KINDS[keeping.shown].trick;
        if let Some(clip) = keeping.model().and_then(|model| model.find(trick)) {
            keeping.player.play_once(clip);
        }
    }

    pub fn about(&self) -> String {
        let model = self.keeping().model();
        model.map_or_else(String::new, |model| {
            format!("{} triangles, {} moving parts", model.triangles(), model.parts())
        })
    }

    /// Turns it as it's dragged. A press that doesn't move it makes it do its trick.
    pub fn follow(&self, event: &PointerEvent) {
        let mut keeping = self.keeping();
        match event.phase {
            PointerPhase::Down => {
                (keeping.held, keeping.gone) = (Some(event.position), 0.0);
                (keeping.speed, keeping.dragged) = (Point::ZERO, Point::ZERO);
            }
            PointerPhase::Move => {
                let Some(from) = keeping.held.replace(event.position) else { return };
                let by = event.position - from;
                keeping.gone += by.length();
                let by = Point::new(by.x * PACE, by.y * PACE);
                keeping.look(by);
                keeping.dragged = keeping.dragged + by;
            }
            PointerPhase::Up => {
                keeping.held = None;
                let pressed = keeping.gone < PRESS;
                drop(keeping);
                if pressed {
                    self.perform();
                }
            }
        }
    }

    pub fn viewport(&self) -> Box<dyn Viewport> {
        Box::new(Pen { creature: self.clone(), stage: None })
    }
}

struct Pen {
    creature: Creature,
    stage: Option<Stage>,
}

impl Viewport for Pen {
    fn draw(&mut self, frame: &ViewportFrame) -> bool {
        if frame.new_device {
            self.stage = None;
        }
        let mut keeping = self.creature.keeping();
        let moving = keeping.step(frame.seconds);
        let changed = std::mem::take(&mut keeping.changed);
        if !(moving || changed || frame.fresh) {
            return false;
        }
        let Some(model) = keeping.model() else { return false };
        let view = View { turn: keeping.turn, tilt: keeping.tilt, zoom: 1.2, background: keeping.background };
        let stage = self.stage.get_or_insert_with(|| Stage::new(frame.device, frame.queue, VIEWPORT_FORMAT));
        let size = (frame.width, frame.height);
        stage.draw(frame.device, frame.queue, frame.target, size, &model, &keeping.player.pose(&model), &view);
        moving
    }
}

#[cfg(test)]
mod tests {
    use guipui::event::{Modifiers, PointerButton, PointerEvent, PointerId, PointerKind, PointerPhase};
    use guipui::geometry::{Point, Size};
    use guipui::paint::Color;
    use guipui_model::model::Model;

    use super::{Creature, KINDS};

    const FRAME: f32 = 1.0 / 60.0;

    #[test]
    fn it_moves_by_as_long_as_each_frame_took() {
        let creature = Creature::default();
        creature.show(0, "idle", true, Color::BLACK);
        let mut keeping = creature.keeping();
        for _ in 0..30 {
            assert!(keeping.step(FRAME));
        }
        let model = keeping.model().unwrap();
        let (now, wanted) = (keeping.player.pose(&model), model.pose(model.find("idle").unwrap(), 0.5));
        assert!(now.joints.iter().zip(&wanted.joints).all(|(one, two)| one.place.distance(two.place) < 1e-3));
    }

    #[test]
    fn it_goes_on_turning_when_let_go_and_comes_to_rest() {
        let creature = Creature::default();
        creature.show(0, "idle", false, Color::BLACK);
        let tell = |phase, across: f32| {
            let position = Point::new(across, 0.0);
            creature.follow(&PointerEvent {
                phase,
                cancelled: false,
                pointer: PointerId::MOUSE,
                kind: PointerKind::Mouse,
                button: PointerButton::Main,
                clicks: 1,
                pressure: 1.0,
                position,
                local: position,
                size: Size::new(300.0, 300.0),
                modifiers: Modifiers::default(),
            });
        };
        tell(PointerPhase::Down, 0.0);
        for frame in 1..=10 {
            tell(PointerPhase::Move, frame as f32 * 5.0);
            creature.keeping().step(FRAME);
        }
        tell(PointerPhase::Up, 50.0);
        let mut turns = vec![creature.keeping().turn];
        while creature.keeping().step(FRAME) {
            turns.push(creature.keeping().turn);
            assert!(turns.len() < 600, "it never came to rest");
        }
        let steps: Vec<f32> = turns.windows(2).map(|pair| pair[0] - pair[1]).collect();
        assert!(turns[0] - turns[turns.len() - 1] > 0.5);
        assert!(steps.windows(2).all(|pair| pair[1] <= pair[0] + 1e-5), "it slows evenly");
    }

    #[test]
    fn every_creature_can_do_all_its_moves() {
        for kind in KINDS {
            let model = Model::read(kind.file).unwrap_or_else(|why| panic!("{}: {why}", kind.name));
            for (_, clip) in kind.loops.into_iter().chain([kind.trick]) {
                let found = model.find(clip).unwrap_or_else(|| panic!("{} can't {clip}", kind.name));
                assert_ne!(model.pose(found, 0.0), model.pose(found, 0.3), "{} stands still in {clip}", kind.name);
            }
        }
    }
}
