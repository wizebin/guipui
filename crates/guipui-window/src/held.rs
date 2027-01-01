//! What's held down and where the pointer is, for what moves by itself to ask as it goes.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashSet;

use guipui::event::{Key, PointerId};
use guipui::geometry::{Point, Rect, Size};
use guipui::ui::Ui;

use crate::pad::{Pad, PadButton};
use crate::{RawButton, RawInput, RawKey, RawTouch};

/// How far a stick has to lean for it to count.
const SLACK: f32 = 0.2;
/// How far from a whole number of steps a frame can be and still be that many.
const NEARLY: f32 = 0.1;

/// When something of the application's own moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moves {
    Always,
    /// When something is pressed, pointed at or let go of, and for as long as it's held, as in a puzzle or a drawing.
    OnInput,
    #[default]
    Never,
}

/// Something to hold down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum By {
    /// A key by where it is, whatever it's marked with, by the name browsers have for it: `KeyW`, `Space`, `ArrowUp`.
    Place(&'static str),
    /// A key by the letter it's marked with.
    Letter(char),
    /// Of any controller. `Input::pads` tells them apart.
    Pad(PadButton),
    /// The first finger on it is the left one, and others are only told to `App::raw`.
    Mouse(RawButton),
}

thread_local! {
    static NAMES: RefCell<HashSet<&'static str>> = RefCell::default();
}

impl By {
    /// A `Place` whose name isn't known until the application runs, as from its settings.
    pub fn place(name: &str) -> By {
        // There are only so many keys, and each name is kept once.
        By::Place(NAMES.with_borrow_mut(|names| {
            names.get(name).copied().unwrap_or_else(|| {
                let kept: &'static str = Box::leak(name.into());
                names.insert(kept);
                kept
            })
        }))
    }
}

/// What someone can do, and all there is to do it by: `const JUMP: Control = Control::new(&[By::Place("Space")])`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control(Cow<'static, [By]>);

impl Control {
    pub const fn new(by: &'static [By]) -> Control {
        Control(Cow::Borrowed(by))
    }

    pub fn by(&self) -> &[By] {
        &self.0
    }
}

impl From<Vec<By>> for Control {
    fn from(by: Vec<By>) -> Control {
        Control(Cow::Owned(by))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Down {
    by: By,
    letter: Option<char>,
    /// It went down while nothing was going on, so it was meant for something else.
    stale: bool,
}

impl Down {
    fn does(&self, control: &Control) -> bool {
        let does = |by: &By| match by {
            By::Letter(letter) => self.letter.is_some_and(|own| own.to_lowercase().eq(letter.to_lowercase())),
            by => *by == self.by,
        };
        !self.stale && control.0.iter().any(does)
    }
}

#[derive(Debug)]
struct Stroke {
    places: Vec<Point>,
    begins: bool,
}

const DRAWS: By = By::Mouse(RawButton::Left);

/// What's held and where the pointer is. What's pressed goes to what has the focus in the interface, and is here only
/// while nothing has.
#[derive(Debug, Default)]
pub struct Input {
    down: Vec<Down>,
    pressed: Vec<Down>,
    let_go: Vec<Down>,
    pads: Vec<Pad>,
    /// The interface has the focus, so keys and controllers are for that.
    taken: bool,
    pointer: Option<Point>,
    trail: Vec<Point>,
    strokes: Vec<Stroke>,
    wheel: Point,
    finger: Option<u64>,
    corner: Point,
    size: Size,
    scale: f32,
    /// Something was done since the last step.
    news: bool,
    /// A step is still to come for what was pressed.
    waits: bool,
}

fn leans(pad: &Pad) -> bool {
    pad.left.length() > SLACK || pad.right.length() > SLACK
}

const ARROWS: [(Control, Point); 4] = [
    (Control::new(&[By::Place("ArrowLeft"), By::Place("KeyA"), By::Pad(PadButton::Left)]), Point::new(-1.0, 0.0)),
    (Control::new(&[By::Place("ArrowRight"), By::Place("KeyD"), By::Pad(PadButton::Right)]), Point::new(1.0, 0.0)),
    (Control::new(&[By::Place("ArrowUp"), By::Place("KeyW"), By::Pad(PadButton::Up)]), Point::new(0.0, -1.0)),
    (Control::new(&[By::Place("ArrowDown"), By::Place("KeyS"), By::Pad(PadButton::Down)]), Point::new(0.0, 1.0)),
];

impl Input {
    /// Whether it's held, or was for a moment since the last step.
    pub fn is_down(&self, control: &Control) -> bool {
        self.down.iter().chain(&self.pressed).any(|down| down.does(control))
    }

    /// Whether it went down since the last step.
    pub fn just_pressed(&self, control: &Control) -> bool {
        self.pressed.iter().any(|down| down.does(control))
    }

    /// Whether it came up since the last step.
    pub fn just_let_go(&self, control: &Control) -> bool {
        self.let_go.iter().any(|down| down.does(control))
    }

    /// Which way the arrow keys, WASD, or the left stick or cross of a controller point, no longer than 1. Down is positive, as
    /// everywhere in the interface.
    pub fn arrows(&self) -> Point {
        let keys =
            ARROWS.iter().filter(|(control, _)| self.is_down(control)).fold(Point::ZERO, |sum, (_, way)| sum + *way);
        let stick = self.pads().iter().map(|pad| pad.left).find(|lean| lean.length() > SLACK).unwrap_or_default();
        let both = keys + stick;
        both * (1.0 / both.length().max(1.0))
    }

    /// Where the pointer is, or was last. None before there has been one.
    pub fn pointer(&self) -> Option<Point> {
        self.pointer.map(|place| place - self.corner)
    }

    /// Everywhere the pointer has been since the last step, held down or not, beginning with where it was then.
    pub fn trail(&self) -> impl Iterator<Item = Point> {
        self.trail.iter().map(|place| *place - self.corner)
    }

    /// What was drawn with the left button, or a finger, since the last step: a line for each time it went down, and one going
    /// on from where the last step left it. None of it is missed, and it begins where it was pressed.
    pub fn strokes(&self) -> impl Iterator<Item = Vec<Point>> {
        let drawn = self.strokes.iter().filter(|stroke| stroke.begins || stroke.places.len() > 1);
        drawn.map(|stroke| stroke.places.iter().map(|place| *place - self.corner).collect())
    }

    /// How far the wheel turned since the last step. Positive `y` is down.
    pub fn wheel(&self) -> Point {
        self.wheel
    }

    /// Every controller, and none while the interface has the focus.
    pub fn pads(&self) -> &[Pad] {
        if self.taken { &[] } else { &self.pads }
    }

    /// How large what the pointer's places are in is: the window's interface, or what `place_in` said.
    pub fn size(&self) -> Size {
        self.size
    }

    /// How many of the screen's pixels there are to each of the interface's.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Counts places from the corner of a part of the interface, for a scene that isn't all of it:
    /// `input.place_in(ui.layout().find("scene").map_or(Rect::ZERO, |node| node.rect))`.
    pub fn place_in(&mut self, area: Rect) {
        self.corner = Point::new(area.x, area.y);
        self.size = Size::new(area.width, area.height);
    }

    pub(crate) fn hear(&mut self, input: &RawInput, heed: Heed) {
        match input {
            RawInput::Key { key, down: true, repeat: false, place, .. } if heed != Heed::Nothing => {
                let letter = if let RawKey::Known(Key::Character(letter)) = key { Some(*letter) } else { None };
                self.press(By::place(place), letter, heed);
            }
            RawInput::Key { down: false, place, .. } => self.release(By::place(place)),
            RawInput::Button { button, down, position } => {
                if self.pointer != Some(*position) {
                    self.moved(*position);
                }
                match down {
                    true if heed != Heed::Nothing => self.press(By::Mouse(*button), None, heed),
                    true => {}
                    false => self.release(By::Mouse(*button)),
                }
            }
            RawInput::Pointer { position } => self.moved(*position),
            RawInput::Wheel { delta, .. } if heed == Heed::All => {
                self.news = true;
                self.wheel += *delta;
            }
            RawInput::Touch { finger, phase, position } => self.touched(*finger, *phase, *position, heed),
            RawInput::Focus(false) => self.let_go(),
            _ => {}
        }
    }

    /// As the window last told of them.
    pub(crate) fn connected(&self) -> &[Pad] {
        &self.pads
    }

    fn touched(&mut self, finger: u64, phase: RawTouch, position: Point, heed: Heed) {
        let first = self.finger.is_none_or(|held| held == finger);
        match phase {
            RawTouch::Down if first && heed != Heed::Nothing => {
                self.finger = Some(finger);
                // It wasn't anywhere on its way here.
                self.trail.clear();
                self.moved(position);
                self.press(By::Mouse(RawButton::Left), None, heed);
            }
            RawTouch::Move if self.finger == Some(finger) => self.moved(position),
            RawTouch::Up | RawTouch::Cancel if self.finger == Some(finger) => {
                self.finger = None;
                self.release(By::Mouse(RawButton::Left));
            }
            _ => {}
        }
    }

    pub(crate) fn hear_pads(&mut self, pads: &[Pad], heed: Heed) {
        self.taken = heed == Heed::Nothing;
        let held = |pads: &[Pad], button: PadButton| pads.iter().any(|pad| pad.is_down(button));
        let before = std::mem::replace(&mut self.pads, pads.to_vec());
        for button in pads.iter().flat_map(|pad| &pad.buttons).filter(|button| !held(&before, **button)) {
            if heed != Heed::Nothing {
                self.press(By::Pad(*button), None, heed);
            }
        }
        for button in before.iter().flat_map(|pad| &pad.buttons).filter(|button| !held(pads, **button)) {
            self.release(By::Pad(*button));
        }
    }

    pub(crate) fn goes_on(&self, moves: Moves) -> bool {
        let held = || self.down.iter().any(|down| !down.stale) || self.pads().iter().any(leans);
        match moves {
            Moves::Always => true,
            Moves::OnInput => self.news || held(),
            Moves::Never => false,
        }
    }

    fn moved(&mut self, place: Point) {
        self.news = true;
        self.pointer = Some(place);
        self.trail.push(place);
        let draws = self.down.iter().any(|down| down.by == DRAWS && !down.stale);
        if let Some(stroke) = self.strokes.last_mut().filter(|_| draws) {
            stroke.places.push(place);
        }
    }

    fn press(&mut self, by: By, letter: Option<char>, heed: Heed) {
        if self.down.iter().any(|down| down.by == by) {
            return;
        }
        let down = Down { by, letter, stale: heed == Heed::Later };
        self.down.push(down);
        if !down.stale {
            self.news = true;
            self.pressed.push(down);
            if let Some(place) = self.pointer.filter(|_| by == DRAWS) {
                self.strokes.push(Stroke { places: vec![place], begins: true });
            }
        }
    }

    fn release(&mut self, by: By) {
        let Some(at) = self.down.iter().position(|down| down.by == by) else { return };
        self.news = true;
        self.let_go.push(self.down.remove(at));
    }

    /// All that's held, as when the window is left.
    fn let_go(&mut self) {
        self.news |= !self.down.is_empty();
        self.let_go.append(&mut self.down);
        self.finger = None;
    }

    /// It turned out to be here to scroll, so nobody hears more of it than they have.
    fn give_up_finger(&mut self) {
        self.finger = None;
        self.strokes.clear();
        let told = self.pressed.len();
        self.pressed.retain(|down| down.by != DRAWS);
        if self.pressed.len() < told {
            self.down.retain(|down| down.by != DRAWS);
        }
        self.release(DRAWS);
    }

    /// Just before a frame, with how the interface is now.
    pub(crate) fn ready<M: Clone + 'static>(&mut self, ui: &mut Ui<M>) {
        self.scale = ui.scale();
        self.taken = ui.takes_keys();
        if self.taken {
            // A finger or a button of the mouse is still where it was.
            let pointed = |down: &mut Down| !matches!(down.by, By::Mouse(_));
            self.let_go.extend(self.down.extract_if(.., pointed));
        }
        if self.finger.is_some_and(|finger| ui.is_dragging(PointerId(finger + 1))) {
            self.give_up_finger();
        }
        self.place_in(ui.room());
    }

    /// Nothing is going on, so what was done is for nobody. What's held stays so.
    pub(crate) fn rest(&mut self) {
        self.waits = false;
        self.stepped();
    }

    /// A frame has gone by, and whatever asked has been told.
    pub(crate) fn framed(&mut self) {
        if !std::mem::take(&mut self.waits) {
            self.stepped();
        }
    }

    fn stepped(&mut self) {
        self.news = false;
        self.pressed.clear();
        self.let_go.clear();
        self.trail.clear();
        self.trail.extend(self.pointer);
        self.strokes.clear();
        if self.down.iter().any(|down| down.by == DRAWS && !down.stale) {
            self.strokes.extend(self.pointer.map(|place| Stroke { places: vec![place], begins: false }));
        }
        self.wheel = Point::ZERO;
    }
}

/// What `Input` makes of something pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heed {
    All,
    /// Nothing until it's let go of and pressed again, as nothing is going on.
    Later,
    /// It's the interface's.
    Nothing,
}

/// A press on something in the interface is for that, and keys are for what has the focus.
pub(crate) fn heed<M: Clone + 'static>(ui: &mut Ui<M>, input: &RawInput, moves: Moves) -> Heed {
    let taken = match input {
        RawInput::Wheel { position, .. } => ui.claims(*position),
        RawInput::Button { position, .. } | RawInput::Touch { position, .. } => ui.claims_press(*position),
        _ => ui.takes_keys(),
    };
    ui.steers_something_else(moves != Moves::Never);
    match moves {
        _ if taken => Heed::Nothing,
        Moves::Always | Moves::OnInput => Heed::All,
        Moves::Never => Heed::Later,
    }
}

/// Makes steps that are all as long out of frames that aren't, so that what goes by them comes out the same on every screen.
/// Have one for an `Input`, as its steps use up what was pressed.
#[derive(Clone, Debug)]
pub struct Pace {
    each: f32,
    owed: f32,
}

impl Pace {
    pub fn per_second(count: f32) -> Pace {
        Pace { each: 1.0 / count.max(1.0), owed: 0.0 }
    }

    /// How long one is, in seconds.
    pub fn each(&self) -> f32 {
        self.each
    }

    /// Calls `step` for each that fits in these seconds and what was left over. What was pressed is told to the first, and
    /// kept for the next frame where there's none.
    pub fn take(&mut self, seconds: f32, input: &mut Input, mut step: impl FnMut(&Input)) {
        self.owed += seconds;
        let fits = self.owed / self.each;
        // A screen that shows nearly as many frames as there are steps gets one in each, and the rest is made up for later.
        let count = if (fits - fits.round()).abs() < NEARLY { fits.round() } else { fits.floor() }.max(0.0);
        self.owed -= count * self.each;
        for _ in 0..count as usize {
            step(input);
            input.stepped();
        }
        input.waits = count == 0.0;
    }

    /// How far it is to the next step, from 0 to 1, for showing what moves in between two of them.
    pub fn ahead(&self) -> f32 {
        (self.owed / self.each).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use guipui::event::Key;
    use guipui::geometry::Point;

    use super::{By, Control, Heed, Input, Moves, Pace};
    use crate::pad::{Pad, PadButton};
    use crate::{RawButton, RawInput, RawKey, RawTouch};

    const JUMP: Control = Control::new(&[By::Place("Space"), By::Pad(PadButton::South), By::Letter('j')]);
    const FIRE: Control = Control::new(&[By::Mouse(RawButton::Left)]);

    fn key(key: Key, place: &str, down: bool) -> RawInput {
        RawInput::key(RawKey::Known(key), place, down)
    }

    fn space(down: bool) -> RawInput {
        key(Key::Space, "Space", down)
    }

    /// Whether it was down and just pressed, in each step of these frames.
    fn told(steps: &mut Pace, input: &mut Input, frames: &[f32]) -> Vec<(bool, bool)> {
        let mut told = Vec::new();
        for seconds in frames {
            steps.take(*seconds, input, |input| told.push((input.is_down(&JUMP), input.just_pressed(&JUMP))));
            input.framed();
        }
        told
    }

    #[test]
    fn a_tap_between_two_steps_is_heard_in_one_and_no_more() {
        let (mut steps, mut input) = (Pace::per_second(60.0), Input::default());
        input.hear(&space(true), Heed::All);
        input.hear(&space(false), Heed::All);
        let quick = 1.0 / 240.0;
        assert_eq!(told(&mut steps, &mut input, &[quick; 8]), [(true, true), (false, false)]);
        input.hear(&space(true), Heed::All);
        assert_eq!(told(&mut steps, &mut input, &[1.0 / 20.0]), [(true, true), (true, false), (true, false)]);
    }

    #[test]
    fn what_was_pressed_at_rest_counts_once_it_is_pressed_again() {
        let mut input = Input::default();
        input.hear(&key(Key::Right, "ArrowRight", true), Heed::All);
        input.hear(&space(true), Heed::Later);
        assert!(!input.is_down(&JUMP) && input.arrows() == Point::new(1.0, 0.0));
        input.hear(&space(false), Heed::All);
        input.hear(&space(true), Heed::All);
        assert!(input.is_down(&JUMP));
        input.hear(&RawInput::Focus(false), Heed::All);
        input.framed();
        assert!(!input.is_down(&JUMP) && input.arrows() == Point::ZERO);
    }

    #[test]
    fn letters_controllers_and_fingers_do_what_keys_do() {
        let mut input = Input::default();
        input.hear(&key(Key::Character('j'), "KeyC", true), Heed::All);
        assert!(input.just_pressed(&JUMP));
        input.hear(&key(Key::Character('j'), "KeyC", false), Heed::All);
        input.framed();
        let pad = Pad { buttons: vec![PadButton::South], left: Point::new(0.0, 0.5), ..Pad::default() };
        input.hear_pads(&[pad], Heed::All);
        assert!(input.just_pressed(&JUMP) && input.arrows() == Point::new(0.0, 0.5));
        input.hear_pads(&[], Heed::All);
        assert!(input.just_let_go(&JUMP));
        input.hear(&RawInput::touch(7, RawTouch::Down, Point::new(5.0, 5.0)), Heed::All);
        input.hear(&RawInput::touch(7, RawTouch::Move, Point::new(9.0, 5.0)), Heed::All);
        input.hear(&RawInput::touch(8, RawTouch::Down, Point::new(90.0, 5.0)), Heed::All);
        assert!(input.is_down(&FIRE));
        assert_eq!(input.trail().collect::<Vec<_>>(), [Point::new(5.0, 5.0), Point::new(9.0, 5.0)]);
        input.framed();
        assert_eq!(input.trail().collect::<Vec<_>>(), [Point::new(9.0, 5.0)]);
    }

    #[test]
    fn what_goes_on_by_input_goes_on_until_a_step_has_heard_it() {
        let (mut steps, mut input) = (Pace::per_second(60.0), Input::default());
        assert!(!input.goes_on(Moves::OnInput));
        input.hear(&RawInput::Pointer { position: Point::new(4.0, 4.0) }, Heed::All);
        let mut frames = 0;
        while input.goes_on(Moves::OnInput) {
            steps.take(1.0 / 240.0, &mut input, |_| ());
            input.framed();
            frames += 1;
        }
        assert_eq!(frames, 4);
        input.hear(&space(true), Heed::All);
        input.framed();
        assert!(input.goes_on(Moves::OnInput) && !input.goes_on(Moves::Never));
    }

    #[test]
    fn a_stroke_begins_where_it_was_pressed_and_goes_on_in_the_next_step() {
        let mut input = Input::default();
        let to = |x: f32| RawInput::Pointer { position: Point::new(x, 0.0) };
        let button = |x: f32, down: bool| RawInput::button(RawButton::Left, down, Point::new(x, 0.0));
        let drawn = |input: &Input| -> Vec<Vec<f32>> {
            input.strokes().map(|stroke| stroke.iter().map(|place| place.x).collect()).collect()
        };
        for done in [to(300.0), to(310.0), button(310.0, true), to(320.0), button(330.0, false), button(400.0, true)] {
            input.hear(&done, Heed::All);
        }
        assert_eq!(drawn(&input), [vec![310.0, 320.0, 330.0], vec![400.0]]);
        input.framed();
        assert!(drawn(&input).is_empty());
        input.hear(&to(410.0), Heed::All);
        assert_eq!(drawn(&input), [[400.0, 410.0]]);
    }

    #[test]
    fn nothing_is_kept_for_what_is_not_going_on() {
        let mut input = Input::default();
        for at in 0..1000 {
            input.hear(&RawInput::Pointer { position: Point::new(at as f32, 0.0) }, Heed::Later);
            input.rest();
        }
        assert_eq!(input.trail().count(), 1);
    }

    #[test]
    fn both_ways_at_once_is_none_and_a_slant_is_no_faster() {
        let mut input = Input::default();
        for (held, place) in [(Key::Right, "ArrowRight"), (Key::Up, "ArrowUp")] {
            input.hear(&key(held, place, true), Heed::All);
        }
        assert!((input.arrows().length() - 1.0).abs() < 1e-5 && input.arrows().y < 0.0);
        input.hear(&key(Key::Character('a'), "KeyA", true), Heed::All);
        assert_eq!(input.arrows(), Point::new(0.0, -1.0));
    }

    #[test]
    fn steps_lose_and_gain_no_time_on_any_screen() {
        for rate in [30.0, 59.94, 60.0, 66.0, 75.0, 120.0, 144.0] {
            let (mut steps, mut input, mut count) = (Pace::per_second(60.0), Input::default(), 0);
            for _ in 0..(rate * 20.0) as usize {
                steps.take(1.0 / rate, &mut input, |_| count += 1);
            }
            assert!((1198..=1201).contains(&count), "{count} at {rate}");
        }
        let (mut steps, mut input) = (Pace::per_second(60.0), Input::default());
        for frame in 0..600 {
            let mut count = 0;
            steps.take(if frame % 2 == 0 { 0.0162 } else { 1.0 / 30.0 - 0.0162 }, &mut input, |_| count += 1);
            assert_eq!(count, 1);
        }
    }
}
