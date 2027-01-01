//! What goes on by itself, in a window there isn't one of.
#![cfg(feature = "live")]

use guipui::animation::{self, Curve};
use guipui::component::{Cx, component};
use guipui::element::{Element, column, row, scroll, stack, text};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::image::Pixmap;
use guipui::paint::{Blend, Color, Transform};
use guipui::ui::Ui;
use guipui_2d::camera::Camera;
use guipui_2d::frame::Frame;
use guipui_2d::live::{Live, Running, live};
use guipui_2d::scene::{Scene, brought, drawn, icon, scene};
use guipui_2d::shape::rect;
use guipui_2d::sheet::{Sheet, sprite};
use guipui_window::app::App;
use guipui_window::bench::Bench;
use guipui_window::held::{By, Control, Input, Moves, Pace};
use guipui_window::{RawButton, RawInput, RawKey, RawTouch};

const FRAME: f32 = 1.0 / 60.0;
const GO: Control = Control::new(&[By::Place("Space")]);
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
    steps: Pace,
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
    let page = Page { scene: Scene::default(), steps: Pace::per_second(60.0), place: 0.0 };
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
        let press = Control::new(&[By::Mouse(RawButton::Left)]);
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

/// A bar as tall as a number that moves, in a component that isn't rendered again.
fn growing(cx: &mut Cx, _: &()) -> Element<()> {
    let tall = cx.animated("tall", 10.0);
    let bar = drawn(tall.clone(), |frame, tall| {
        let tall = frame.follow(tall);
        frame.draw(rect(Rect::new(0.0, 0.0, 80.0, tall), Color::WHITE));
    });
    bar.key("bar").on_press(tall.play(animation::Steps::new().wait(0.1).ease_to(50.0, 0.2, Curve::Linear)))
}

struct Grows;

impl App for Grows {
    type Message = ();

    fn view(&self) -> Element<()> {
        component(growing, ())
    }

    fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}
}

#[test]
fn a_drawing_follows_a_number_and_rests_with_it() {
    let mut bench = Bench::with_fonts(SIZE, |_handle, _window| Grows);
    if bench.draw(FRAME).is_none() {
        return;
    }
    let tall = |bench: &mut Bench<Grows>| (0..60).filter(|y| bench.picture(1.0).pixel(5, *y) == [255; 4]).count();
    assert_eq!((tall(&mut bench), bench.draw(FRAME)), (10, Some(false)));
    bench.act(|ui| ui.click_key("bar"));
    let frames = |bench: &mut Bench<Grows>, count: usize| {
        for _ in 0..count {
            bench.run(FRAME);
            bench.draw(FRAME);
        }
    };
    frames(&mut bench, 12);
    let part = tall(&mut bench);
    assert!((15..45).contains(&part), "{part}");
    frames(&mut bench, 20);
    assert_eq!((tall(&mut bench), bench.draw(FRAME), bench.ui.needs_frame()), (50, Some(false), false));
}

/// A scene and an interface seen by one camera.
struct Signs(Camera);

impl App for Signs {
    type Message = ();

    fn view(&self) -> Element<()> {
        let post = drawn(self.0, |frame, camera| {
            frame.camera(*camera);
            frame.draw(rect(Rect::new(10.0, 10.0, 4.0, 2.0), Color::WHITE));
        });
        let corner = |left: f32, top: f32| Insets { left, top, ..Insets::ZERO };
        let sign = row().key("sign").absolute().margin(corner(10.0, 10.0)).size(4, 2).on_press(());
        let name = row().key("name").size(12, 6).on_press(());
        stack()
            .fill()
            .child(post)
            .child(stack().fill().motion(self.0.motion()).child(sign))
            .child(self.0.show((10.0, 10.0), row().key("placed").size(4, 2).on_press(())))
            .child(self.0.pin((12.0, 10.0), name))
    }

    fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}
}

#[test]
fn an_interface_goes_along_with_what_a_camera_sees() {
    let straight = Camera::zoomed(5.0).toward((12.0, 11.0));
    for camera in
        [straight, straight.whole_pixels(2.0), straight.turned(0.5), Camera::seeing(12.0).toward((12.0, 11.0))]
    {
        for size in [SIZE, Size::new(120.0, 90.0)] {
            let mut bench = Bench::new(size, |_handle, _window| Signs(camera));
            let near = |one: Point, other: Point| assert!((one - other).length() < 1.01, "{one:?} and {other:?}");
            near(bench.ui.point_on("sign"), camera.on_screen((12.0, 11.0), size, 1.0));
            near(bench.ui.point_on("placed"), camera.on_screen((12.0, 11.0), size, 1.0));
            near(bench.ui.point_on("name"), camera.on_screen((12.0, 10.0), size, 1.0) - Point::new(0.0, 3.0));
        }
    }
}

/// A box that ends part of the way through a pixel, looked at from near.
struct Near(f32);

impl App for Near {
    type Message = f32;

    fn view(&self) -> Element<f32> {
        let edge = drawn((), |frame, _| frame.draw(rect(Rect::new(0.0, 0.0, 5.3, 10.0), Color::WHITE)));
        let zoom = Transform { origin: Point::ZERO, ..Transform::NONE }.scaled(self.0);
        stack().fill().background(Color::BLACK).child(stack().absolute().size(10, 10).transform(zoom).child(edge))
    }

    fn update(&mut self, times: f32, _ui: &mut Ui<f32>) {
        self.0 = times;
    }
}

#[test]
fn a_scene_is_as_sharp_where_it_is_zoomed_into() {
    let mut bench = Bench::with_fonts(SIZE, |_handle, _window| Near(1.0));
    if bench.draw(FRAME).is_none() {
        return;
    }
    for times in [1.0, 4.0, 5.9, 2.0] {
        bench.send([times]);
        // Until it has been still for a while it's only about as large as it has to be.
        bench.run(0.5);
        let goes_on = bench.draw(FRAME);
        let row: Vec<u8> = (0..60).map(|x| bench.picture(1.0).pixel(x, 5)[0]).collect();
        let blended = row.iter().filter(|level| !matches!(level, 0 | 255)).count();
        let white = row.iter().filter(|level| **level == 255).count();
        assert!(blended <= 2 && white.abs_diff((5.3 * times) as usize) <= 1, "{times}: {row:?}");
        assert_eq!(goes_on, Some(false));
    }
}

/// A scene with another on a screen in it.
struct Set {
    outer: Scene,
    inner: Scene,
}

impl App for Set {
    type Message = Color;

    fn view(&self) -> Element<Color> {
        scene(&self.outer)
    }

    fn update(&mut self, color: Color, _ui: &mut Ui<Color>) {
        self.inner.draw(|frame| frame.background(color));
    }
}

fn middle(bench: &mut Bench<Set>) -> [u8; 4] {
    bench.picture(1.0).pixel(40, 30)
}

#[test]
fn what_changes_on_a_screen_in_a_scene_shows_and_then_rests() {
    let (outer, inner) = (Scene::default(), Scene::default());
    let middling = Sheet::shown(&inner, 20, 20).whole();
    let between = Scene::default();
    between.draw(|frame| frame.draw(sprite(&middling, (10.0, 10.0))));
    let screen = Sheet::shown(&between, 20, 20).whole();
    outer.draw(|frame| frame.draw(sprite(&screen, (40.0, 30.0))));
    let mut bench = Bench::with_fonts(SIZE, |_handle, _window| Set { outer, inner });
    if bench.draw(FRAME).is_none() {
        return;
    }
    for (color, pixel) in
        [(Color::srgb(1.0, 0.0, 0.0), [255, 0, 0, 255]), (Color::srgb(0.0, 0.0, 1.0), [0, 0, 255, 255])]
    {
        bench.send([color]);
        assert_eq!(bench.draw(FRAME), Some(false));
        assert_eq!(middle(&mut bench), pixel);
    }
}

#[test]
fn a_scene_that_shows_itself_has_its_last_picture_and_rests() {
    let outer = Scene::default();
    let own = Sheet::shown(&outer, 80, 60).whole();
    let draw = |color: Color| {
        outer.draw(|frame| {
            frame.background(color);
            frame.draw(sprite(&own, (40.0, 30.0)).sized(40.0, 30.0));
        });
    };
    draw(Color::srgb(1.0, 0.0, 0.0));
    let shown = outer.clone();
    let mut bench = Bench::with_fonts(SIZE, |_handle, _window| Set { outer: shown, inner: Scene::default() });
    if bench.draw(FRAME).is_none() {
        return;
    }
    assert_eq!(bench.draw(FRAME), Some(false));
    draw(Color::srgb(0.0, 0.0, 1.0));
    assert_eq!(bench.draw(FRAME), Some(false));
    assert_eq!(bench.picture(1.0).pixel(5, 5), [0, 0, 255, 255]);
}

#[test]
fn a_cell_is_as_large_as_it_fits_in_the_interface() {
    struct Icon(Sheet);
    impl App for Icon {
        type Message = ();

        fn view(&self) -> Element<()> {
            stack().fill().background(Color::BLACK).child(stack().size(40, 20).child(icon(&self.0.cell(0, 0))))
        }

        fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}
    }
    let red = Pixmap::picture(2, 2, [255, 0, 0, 255].repeat(4));
    let mut bench = Bench::with_fonts(SIZE, |_handle, _window| Icon(Sheet::new(red, 2)));
    if bench.draw(FRAME).is_none() {
        return;
    }
    let picture = bench.picture(1.0);
    let row = [5, 11, 28, 35].map(|x| picture.pixel(x, 10)[0]);
    assert_eq!(row, [0, 255, 255, 0]);
}

#[test]
fn words_far_away_in_a_scene_are_on_one_line_as_they_are_near() {
    struct Far(f32);
    impl App for Far {
        type Message = ();

        fn view(&self) -> Element<()> {
            let camera = Camera::default().toward((self.0, 0.0));
            stack().fill().child(camera.show((self.0, 0.0), text("Words").key("words")))
        }

        fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}
    }
    let size = |place: f32| {
        let mut bench = Bench::new(SIZE, |_handle, _window| Far(place));
        let Rect { width, height, .. } = bench.ui.layout().find("words").expect("it's there").rect;
        (width, height)
    };
    assert_eq!(size(1000.0), size(0.0));
}

#[test]
fn a_press_on_a_button_under_the_light_is_not_for_the_scene() {
    let heard = |x: f32, y: f32| {
        let round = |inner| {
            let button = row().absolute().size(20, 20).on_press(());
            let light = drawn((), |_frame, _| ()).blend(Blend::Multiply).decorative();
            stack().child(inner).child(button).child(light)
        };
        let mut bench = Bench::new(SIZE, move |_handle, _window| Paged { round, ..Paged::default() });
        bench.hear(&RawInput::button(RawButton::Left, true, Point::new(x, y)));
        bench.draw(FRAME);
        bench.app().pressed.len()
    };
    assert_eq!((heard(30.0, 30.0), heard(60.0, 50.0)), (0, 1));
}

#[test]
fn one_that_follows_a_number_goes_on_wherever_it_is_shown() {
    fn twice(cx: &mut Cx, _: &()) -> Element<()> {
        let tall = cx.animated("tall", 0.0);
        let bar = drawn(tall.clone(), |frame, tall| {
            let (part, Size { width, height }) = (frame.follow(tall), frame.size());
            frame.draw(rect(Rect::new(0.0, 0.0, width * part, height), Color::WHITE));
        });
        let each = |width: u32| stack().size(width, 20).child(bar.clone());
        column().child(each(20)).child(each(40)).child(row().key("go").size(9, 9).on_press(tall.set(1.0)))
    }
    struct Twice;
    impl App for Twice {
        type Message = ();

        fn view(&self) -> Element<()> {
            stack().fill().background(Color::BLACK).child(component(twice, ()))
        }

        fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}
    }
    let mut bench = Bench::with_fonts(SIZE, |_handle, _window| Twice);
    if bench.draw(FRAME).is_none() {
        return;
    }
    bench.act(|ui| ui.click_key("go"));
    assert_eq!(bench.draw(FRAME), Some(false));
    let picture = bench.picture(1.0);
    assert_eq!((picture.pixel(18, 10)[0], picture.pixel(38, 30)[0]), (255, 255));
}

/// A page of one element, made by this.
struct Plain<Make>(Make);

impl<Make: Fn() -> Element<()> + 'static> App for Plain<Make> {
    type Message = ();

    fn view(&self) -> Element<()> {
        stack().fill().background(Color::BLACK).child((self.0)())
    }

    fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}
}

fn plain<Make: Fn() -> Element<()> + 'static>(make: Make) -> Bench<Plain<Make>> {
    Bench::with_fonts(SIZE, |_handle, _window| Plain(make))
}

#[test]
fn what_changes_within_a_scene_shows_wherever_that_is_shown() {
    let (outer, inner) = (Scene::default(), Scene::default());
    let screen = Sheet::shown(&inner, 20, 20).whole();
    outer.draw(|frame| {
        frame.camera(Camera::seeing(20.0));
        frame.draw(sprite(&screen, (10.0, 10.0)));
    });
    let twice = || {
        let outer = outer.clone();
        plain(move || {
            column().child(stack().size(20, 20).child(scene(&outer))).child(stack().size(30, 30).child(scene(&outer)))
        })
    };
    let (mut one, mut other) = (twice(), twice());
    for (color, red) in [(Color::WHITE, 255), (Color::BLACK, 0), (Color::WHITE, 255)] {
        inner.draw(|frame| frame.background(color));
        for bench in [&mut one, &mut other] {
            bench.send([()]);
            if bench.draw(FRAME).is_none() {
                return;
            }
            let picture = bench.picture(1.0);
            assert_eq!([(10, 10), (15, 35)].map(|(x, y)| picture.pixel(x, y)[0]), [red, red]);
            assert_eq!(bench.draw(FRAME), Some(false));
        }
    }
}

#[test]
fn what_is_written_in_a_sheet_shows_in_what_drew_from_it() {
    let sheet = Sheet::new(Pixmap::picture(2, 2, [255, 0, 0, 255].repeat(4)), 2);
    let given = sheet.clone();
    let mut bench = plain(move || icon(&given.cell(0, 0)));
    if bench.draw(FRAME).is_none() {
        return;
    }
    sheet.write(0, 0, &Pixmap::picture(2, 2, [0, 255, 0, 255].repeat(4)));
    bench.send([()]);
    bench.draw(FRAME);
    assert_eq!(bench.picture(1.0).pixel(40, 30), [0, 255, 0, 255]);
}

#[test]
fn a_scene_of_whole_pixels_is_as_large_as_it_was_however_it_is_zoomed() {
    for times in [1.0, 1.9, 4.0] {
        let mut bench = plain(move || {
            let pixels = drawn((), |frame, _| {
                frame.camera(Camera::zoomed(1.0).whole_pixels(1.0));
                frame.draw(rect(Rect::new(0.0, 0.0, 10.0, 10.0), Color::WHITE));
            });
            let zoom = Transform { origin: Point::ZERO, ..Transform::NONE }.scaled(times);
            stack().absolute().size(15, 15).transform(zoom).child(pixels)
        });
        bench.run(0.5);
        if bench.draw(FRAME).is_none() {
            return;
        }
        let picture = bench.picture(1.0);
        let white = (0..80).filter(|x| picture.pixel(*x, 5)[0] > 127).count();
        assert!(white.abs_diff((10.0 * times) as usize) <= 1, "{white} at {times}");
    }
}

#[test]
fn a_scene_with_itself_on_a_sheet_is_as_large_as_its_element() {
    let (shown, map) = (Scene::default(), Scene::default());
    let small = Sheet::shown(&shown, 30, 20).whole();
    map.draw(|frame| frame.draw(sprite(&small, (20.0, 20.0))));
    let given = (shown.clone(), map.clone());
    let mut bench = plain(move || column().child(scene(&given.0).size(80, 40)).child(scene(&given.1).size(80, 20)));
    if bench.draw(FRAME).is_none() {
        return;
    }
    let mut size = Size::ZERO;
    shown.draw(|frame| size = frame.size());
    assert_eq!(size, Size::new(80.0, 40.0));
}

#[test]
fn a_screen_follows_a_number_while_what_it_is_in_rests() {
    fn page(cx: &mut Cx, _: &()) -> Element<()> {
        let tall = cx.animated("tall", 0.0);
        let inner = cx.memo("inner", (), || {
            let bar = brought(tall.clone(), |frame, tall| {
                let part = frame.follow(tall);
                frame.draw(rect(Rect::new(0.0, 0.0, 80.0 * part, 60.0), Color::WHITE));
            });
            Sheet::shown(bar, 80, 60).whole()
        });
        let outer = drawn(inner, |frame, inner| frame.draw(sprite(inner, (40.0, 30.0))));
        stack().fill().child(outer).child(row().key("go").size(9, 9).on_press(tall.set(1.0)))
    }
    let mut bench = plain(|| component(page, ()));
    if bench.draw(FRAME).is_none() {
        return;
    }
    assert_eq!(bench.picture(1.0).pixel(70, 30)[0], 0);
    bench.act(|ui| ui.click_key("go"));
    bench.draw(FRAME);
    assert_eq!((bench.picture(1.0).pixel(70, 30)[0], bench.draw(FRAME)), (255, Some(false)));
}
