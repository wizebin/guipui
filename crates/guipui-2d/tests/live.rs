//! What goes on by itself, in a window there isn't one of.
#![cfg(feature = "live")]

use guipui::element::{Element, column, scroll, text};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::Color;
use guipui::ui::Ui;
use guipui_2d::frame::Frame;
use guipui_2d::live::{Live, Running, live};
use guipui_2d::scene::{Scene, drawn, scene};
use guipui_2d::shape::rect;
use guipui_window::app::App;
use guipui_window::bench::Bench;
use guipui_window::held::{Action, By, Input, Moves, Steps};
use guipui_window::{RawButton, RawInput, RawKey, RawTouch};

const FRAME: f32 = 1.0 / 60.0;
const GO: Action = Action::new(&[By::Place("Space")]);
const SIZE: Size = Size::new(80.0, 60.0);

struct Walk {
    steps: u32,
    across: f32,
    jumps: u32,
    left: Option<u32>,
    by_input: bool,
    pointer: Option<Point>,
    color: Color,
}

impl Default for Walk {
    fn default() -> Walk {
        Walk {
            steps: 0,
            across: 0.0,
            jumps: 0,
            left: None,
            by_input: false,
            pointer: None,
            color: Color::srgb(1.0, 0.0, 0.0),
        }
    }
}

impl App for Walk {
    type Message = Color;

    fn view(&self) -> Element<Color> {
        let words = text(format!("{} steps", self.steps)).key("steps");
        column().child(words).child(text("Blue").key("blue").on_press(Color::srgb(0.0, 0.0, 1.0)))
    }

    fn update(&mut self, color: Color, _ui: &mut Ui<Color>) {
        self.color = color;
    }
}

impl Live for Walk {
    fn step(&mut self, input: &Input) {
        self.steps += 1;
        self.pointer = input.pointer();
        self.across += input.arrows().x;
        self.jumps += u32::from(input.just_pressed(&GO));
        self.left = self.left.map(|left| left - 1);
    }

    fn draw(&self, frame: &mut Frame) {
        let Size { width, height } = frame.size();
        frame.draw(rect(Rect::new(width - 10.0, height - 10.0, 10.0, 10.0), self.color));
    }

    fn goes_on(&self) -> Moves {
        match self.left {
            Some(0) => Moves::Never,
            _ if self.by_input => Moves::OnInput,
            _ => Moves::Always,
        }
    }
}

fn bench(walk: Walk) -> Bench<Running<Walk>> {
    Bench::with_fonts(SIZE, |_handle, _window| live(walk))
}

fn space(down: bool) -> RawInput {
    RawInput::key(RawKey::Known(guipui::event::Key::Space), "Space", down)
}

fn corner(bench: &mut Bench<impl App>) -> [u8; 4] {
    bench.picture(1.0).pixel(75, 55)
}

#[test]
fn it_steps_shows_what_changed_and_draws_behind_the_interface() {
    let mut bench = bench(Walk::default());
    if bench.draw(FRAME).is_none() {
        return;
    }
    bench.draw(FRAME * 2.0);
    assert_eq!(bench.app().steps, 3);
    assert_eq!(bench.ui.visible_texts()[0], "3 steps");
    assert_eq!(corner(&mut bench), [255, 0, 0, 255]);
}

#[test]
fn arrows_steer_it_and_leave_the_focus_alone_until_it_is_in_the_interface() {
    let mut bench = bench(Walk::default());
    let right = |down| RawInput::key(RawKey::Known(guipui::event::Key::Right), "ArrowRight", down);
    bench.hear(&right(true));
    bench.draw(FRAME);
    bench.draw(FRAME);
    assert_eq!((bench.app().across, bench.ui.focused()), (2.0, None));
    bench.hear(&right(false));
    bench.hear(&RawInput::key(RawKey::Known(guipui::event::Key::Tab), "Tab", true));
    bench.hear(&right(true));
    bench.draw(FRAME);
    assert_eq!(bench.ui.focused_key().as_deref(), Some("blue"));
    assert_eq!(bench.app().across, 2.0);
}

#[test]
fn once_it_is_over_it_costs_nothing_and_still_shows_what_a_message_changed() {
    let mut bench = bench(Walk { left: Some(2), ..Walk::default() });
    let Some(goes_on) = bench.draw(FRAME) else { return };
    assert!(goes_on);
    // More than is left, in one frame.
    assert_eq!((bench.draw(FRAME * 5.0), bench.app().steps), (Some(false), 2));
    bench.hear(&space(true));
    bench.draw(FRAME);
    assert_eq!(bench.app().steps, 2);
    bench.act(|ui| ui.click_key("blue"));
    assert_eq!(corner(&mut bench), [0, 0, 255, 255]);
}

#[test]
fn what_goes_on_by_input_rests_until_there_is_some() {
    let mut bench = bench(Walk { by_input: true, ..Walk::default() });
    let Some(goes_on) = bench.draw(FRAME) else { return };
    assert_eq!((goes_on, bench.app().steps), (false, 0));
    bench.hear(&space(true));
    bench.draw(FRAME);
    bench.hear(&space(false));
    bench.draw(FRAME);
    assert_eq!((bench.draw(FRAME), bench.app().steps, bench.app().jumps), (Some(false), 2, 1));
}

/// A game in a part of a page, kept and stepped by the application itself.
struct Page {
    scene: Scene,
    steps: Steps,
    place: f32,
}

impl App for Page {
    type Message = ();

    fn view(&self) -> Element<()> {
        let wave = drawn(vec![1.0_f32, 3.0], |frame, heights| {
            let wide = frame.size().width / heights.len() as f32;
            for (at, height) in heights.iter().enumerate() {
                frame.draw(rect(Rect::new(at as f32 * wide, 0.0, wide, *height), Color::WHITE));
            }
        });
        column().child(scene(&self.scene).height(20)).child(wave.height(10))
    }

    fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}

    fn moves(&self) -> Moves {
        Moves::Always
    }

    fn frame(&mut self, seconds: f32, input: &mut Input, _ui: &mut Ui<()>) -> bool {
        self.steps.take(seconds, input, |_| self.place += 10.0);
        self.scene.draw(|frame| frame.draw(rect(Rect::new(self.place, 0.0, 10.0, 20.0), Color::WHITE)));
        false
    }
}

#[test]
fn a_scene_and_a_drawing_are_parts_of_a_page() {
    let page = Page { scene: Scene::default(), steps: Steps::per_second(60.0), place: 0.0 };
    let mut bench = Bench::with_fonts(SIZE, |_handle, _window| page);
    if bench.draw(FRAME).is_none() {
        return;
    }
    let lit = |bench: &mut Bench<Page>, x: f32, y: f32| {
        let Point { x, y } = Point::new(x, y);
        bench.picture(1.0).pixel(x as u32, y as u32) == [255; 4]
    };
    assert!(lit(&mut bench, 15.0, 10.0) && !lit(&mut bench, 25.0, 10.0));
    bench.draw(FRAME);
    assert!(!lit(&mut bench, 15.0, 10.0) && lit(&mut bench, 25.0, 10.0));
    assert!(!lit(&mut bench, 5.0, 22.0) && lit(&mut bench, 45.0, 22.0));
}

/// What opens over a game, with a button that goes on and is gone.
struct Paused {
    paused: bool,
    steps: u32,
    jumps: u32,
}

impl App for Paused {
    type Message = bool;

    fn view(&self) -> Element<bool> {
        let menu = self.paused.then(|| column().focus_scope().child(text("Go on").key("go-on").on_press(false)));
        column().child(text("Pause").key("pause").on_press(true)).child(menu)
    }

    fn update(&mut self, paused: bool, _ui: &mut Ui<bool>) {
        self.paused = paused;
    }
}

impl Live for Paused {
    fn step(&mut self, input: &Input) {
        self.steps += 1;
        self.jumps += u32::from(input.just_pressed(&GO));
    }

    fn draw(&self, _frame: &mut Frame) {}

    fn goes_on(&self) -> Moves {
        if self.paused { Moves::Never } else { Moves::Always }
    }
}

#[test]
fn keys_are_heard_again_once_the_menu_that_had_the_focus_is_gone() {
    let mut bench = Bench::new(SIZE, |_handle, _window| live(Paused { paused: true, steps: 0, jumps: 0 }));
    let (tab, enter) = (guipui::event::Key::Tab, guipui::event::Key::Enter);
    for down in [true, false] {
        bench.hear(&RawInput::key(RawKey::Known(tab), "Tab", down));
    }
    bench.hear(&space(true));
    bench.hear(&space(false));
    for down in [true, false] {
        bench.hear(&RawInput::key(RawKey::Known(enter), "Enter", down));
    }
    bench.draw(FRAME);
    assert_eq!((bench.app().paused, bench.app().steps, bench.app().jumps), (false, 1, 0));
    bench.hear(&space(true));
    bench.draw(FRAME);
    assert_eq!(bench.app().jumps, 1);
}

#[test]
fn it_begins_with_one_step_after_a_rest_and_takes_none_while_nobody_sees_it() {
    let mut bench = bench(Walk { by_input: true, ..Walk::default() });
    for expected in [1, 2] {
        bench.hear(&RawInput::Pointer { position: Point::new(expected as f32, 1.0) });
        bench.draw(0.1);
        assert_eq!(bench.app().steps, expected);
        bench.draw(0.1);
    }
    bench.app_mut().by_input = false;
    bench.showing(guipui_window::Showing { seen: false, focused: false });
    bench.draw(0.1);
    assert_eq!(bench.app().steps, 2);
}

/// A scene in a page, in whatever is round it.
struct Paged {
    scene: Scene,
    round: fn(Element<()>) -> Element<()>,
    pressed: Vec<Point>,
    held: bool,
    lets_scroll: bool,
}

impl Default for Paged {
    fn default() -> Paged {
        Paged { scene: Scene::default(), round: |inner| inner, pressed: Vec::new(), held: false, lets_scroll: false }
    }
}

impl App for Paged {
    type Message = ();

    fn view(&self) -> Element<()> {
        let shown = scene(&self.scene).key("scene").size(80, 60);
        let shown = if self.lets_scroll { shown.keeps_drags(false) } else { shown };
        column().pad(20).child((self.round)(column().child(shown)))
    }

    fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}

    fn moves(&self) -> Moves {
        Moves::Always
    }

    fn frame(&mut self, _seconds: f32, input: &mut Input, ui: &mut Ui<()>) -> bool {
        input.place_in(ui.layout().find("scene").expect("it's shown").rect);
        let press = Action::new(&[By::Mouse(RawButton::Left)]);
        let pressed = input.just_pressed(&press);
        self.held = input.is_down(&press);
        self.pressed.extend(input.pointer().filter(|_| pressed));
        false
    }
}

#[test]
fn a_scene_hears_a_press_on_it_whatever_scrolls_round_it_but_not_one_on_a_button_it_is_in() {
    let hears = |round: fn(Element<()>) -> Element<()>| {
        let mut bench =
            Bench::new(SIZE, move |_handle, _window| Paged { scene: Scene::default(), round, ..Paged::default() });
        bench.hear(&RawInput::button(RawButton::Left, true, Point::new(30.0, 30.0)));
        bench.draw(FRAME);
        bench.app().pressed.clone()
    };
    for round in
        [|inner| inner, |inner| scroll().height(40).child(inner), |inner: Element<()>| inner.blocks_pointer(true)]
    {
        assert_eq!(hears(round), [Point::new(10.0, 10.0)]);
    }
    assert!(hears(|inner| inner.on_press(())).is_empty());
}

#[test]
fn a_finger_is_where_it_is_in_the_scene_below_a_notch() {
    let mut bench = bench(Walk { by_input: true, ..Walk::default() });
    bench.ui.set_safe_area(Insets { top: 20.0, ..Insets::ZERO });
    bench.hear(&RawInput::Pointer { position: Point::new(30.0, 50.0) });
    bench.draw(FRAME);
    assert_eq!(bench.app().pointer, Some(Point::new(30.0, 30.0)));
}

#[test]
fn a_finger_that_scrolls_the_page_is_not_the_scenes_and_a_scene_keeps_it() {
    fn scrolled(inner: Element<()>) -> Element<()> {
        scroll().key("page").height(40).child(inner)
    }
    let held = |lets_scroll: bool, by: Point| {
        let mut bench = Bench::new(SIZE, move |_handle, _window| Paged {
            scene: Scene::default(),
            round: scrolled,
            lets_scroll,
            ..Paged::default()
        });
        let from = Point::new(30.0, 35.0);
        bench.hear(&RawInput::touch(1, RawTouch::Down, from));
        bench.draw(FRAME);
        for part in [0.5, 1.0] {
            bench.hear(&RawInput::touch(1, RawTouch::Move, from + by * part));
            bench.draw(FRAME);
        }
        let moved = bench.ui.layout().find("scene").expect("it's shown").rect.y < 20.0;
        (bench.app().held, moved)
    };
    let (up, across) = (Point::new(0.0, -30.0), Point::new(30.0, 0.0));
    assert_eq!(held(true, up), (false, true));
    assert_eq!([up, across].map(|by| held(false, by)), [(true, false); 2]);
}
