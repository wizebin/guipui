use std::f32::consts::PI;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui_model::model::Model;
use guipui_model::player::Player;
use guipui_model::stage::View;
use guipui_wgpu::draws::{Draws, Gpu, Place};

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

static MODELS: [OnceLock<Option<Arc<Model>>>; KINDS.len()] = [const { OnceLock::new() }; KINDS.len()];

/// Read once, when it's first wanted.
pub fn model(kind: usize) -> Option<Arc<Model>> {
    MODELS[kind].get_or_init(|| Model::read(KINDS[kind].file).ok().map(Arc::new)).clone()
}

const PACE: f32 = 0.011;
const DRAG: f32 = 3.0;
const STILL: f32 = 0.02;
const PRESS: f32 = 6.0;

struct Keeping {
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
    /// Of the window, when it last moved on.
    frame: u64,
    changes: u64,
}

/// The creature on show, shared between the page that says what it does and what draws it.
#[derive(Clone)]
pub struct Creature(Arc<Mutex<Keeping>>);

impl Default for Creature {
    fn default() -> Creature {
        Creature(Arc::new(Mutex::new(Keeping {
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
            frame: 0,
            changes: 0,
        })))
    }
}

impl PartialEq for Creature {
    fn eq(&self, other: &Creature) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Keeping {
    fn model(&self) -> Option<Arc<Model>> {
        model(self.shown)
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
        if !same || keeping.playing != playing || keeping.background != background {
            keeping.changes += 1;
        }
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
        keeping.changes += 1;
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
                keeping.dragged += by;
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
}

impl Draws for Creature {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let mut keeping = self.keeping();
        // Shown in two sizes it's drawn twice in a frame.
        let passed = if keeping.frame == place.frame { 0.0 } else { place.seconds };
        keeping.frame = place.frame;
        let moving = keeping.step(passed);
        let Some(model) = keeping.model() else { return false };
        let view = View { turn: keeping.turn, tilt: keeping.tilt, zoom: 1.2, background: keeping.background };
        let pose = keeping.player.pose(&model);
        drop(keeping);
        view.draw(gpu, place, &model, &pose);
        moving
    }

    fn drawn_from(&self) -> u64 {
        self.keeping().changes
    }
}

#[cfg(test)]
mod tests {
    use guipui::element::row;
    use guipui::event::{PointerEvent, PointerPhase};
    use guipui::geometry::{Point, Size};
    use guipui::paint::Color;
    use guipui::ui::Ui;
    use guipui_model::model::Model;
    use guipui_wgpu::draws::{FORMAT, drawn_by};
    use guipui_wgpu::{Renderer, headless};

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
    fn one_shown_twice_moves_no_faster() {
        let Some((device, queue)) = headless() else { return };
        let mut renderer = Renderer::new(device, queue, FORMAT);
        let mut reached = |sizes: &[f32]| {
            let creature = Creature::default();
            creature.show(0, "idle", true, Color::BLACK);
            let all = sizes.iter().map(|side| drawn_by::<(), _>(creature.clone()).size(*side, *side));
            let mut ui = Ui::new(Size::new(100.0, 100.0), row().children(all));
            for _ in 0..30 {
                renderer.draw_pictures(&ui.display_list(), 1.0, FRAME);
            }
            let keeping = creature.keeping();
            keeping.player.pose(&keeping.model().unwrap())
        };
        assert_eq!(reached(&[20.0]), reached(&[20.0, 30.0]));
    }

    #[test]
    fn it_goes_on_turning_when_let_go_and_comes_to_rest() {
        let creature = Creature::default();
        creature.show(0, "idle", false, Color::BLACK);
        let tell = |phase, across: f32| {
            creature.follow(&PointerEvent::new(phase, Point::new(across, 0.0)));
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
