//! Pictures that change, worn by models.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use guipui::element::{Element, column, panel, stack};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;
use guipui::paint::image::Pixmap;
use guipui::paint::panel::Panel;
use guipui::paint::picture::Picture;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_model::cover::Cover;
use guipui_model::element::picture;
use guipui_model::mesh::{Corner, Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::scene::{Camera, Lens, Placed, Scene};
use guipui_model::stage::View;
use guipui_wgpu::draws::{Draws, FORMAT, Gpu, Place, drawn_by};
use guipui_wgpu::{Renderer, headless};

const SIDE: u32 = 100;
const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const BLUE: Color = Color::srgb(0.0, 0.0, 1.0);

/// A flat screen that faces the camera and fills this much of what's seen.
struct Screen(Arc<Model>, f32, Color);

impl PartialEq for Screen {
    fn eq(&self, other: &Screen) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Screen {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let models = [Placed::new(&self.0, self.0.rest()).sized(self.1)];
        let camera = Camera::new(Vec3::Z * 5.0, Vec3::ZERO).lens(Lens::Flat(2.0));
        Scene { background: self.2, ..Scene::new(camera, &models) }.draw(gpu, place);
        false
    }
}

fn screen(cover: Cover, see_through: bool) -> Arc<Model> {
    let surface = Surface { unlit: true, see_through, ..Color::WHITE.into() };
    let corners = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::ONE, Vec2::new(-1.0, 1.0)];
    let corners = corners.map(|corner| corner.extend(0.0));
    Arc::new(Mesh::default().face(&corners, surface).pictured(&Arc::new(cover)).into())
}

struct Window(Renderer, Ui<()>);

impl Window {
    fn new(shown: Element<()>) -> Option<Window> {
        let (device, queue) = headless()?;
        let side = SIDE as f32;
        Some(Window(Renderer::new(device, queue, FORMAT), Ui::new(Size::new(side, side), shown.fill())))
    }

    fn frame(&mut self) -> Pixmap {
        let commands = self.1.display_list();
        self.0.draw_pictures(&commands, 1.0, 0.016);
        self.0.draw_to_pixmap(&commands, &Fonts::default(), SIDE, SIDE, 1.0)
    }
}

fn near(pixel: [u8; 4], wanted: [u8; 3]) {
    let close = pixel.iter().zip(wanted).all(|(one, other)| one.abs_diff(other) < 12);
    assert!(close, "{pixel:?} isn't {wanted:?}");
}

#[test]
fn a_canvas_on_a_model_keeps_up_with_what_is_drawn_on_it() {
    let canvas = Canvas::new(64, 64);
    canvas.draw(|painter| painter.rect(Rect::new(0.0, 0.0, 64.0, 64.0), 0.0, RED));
    let shown = drawn_by(Screen(screen(Cover::shown(&canvas, 64, 64), false), 1.0, Color::BLACK));
    let Some(mut window) = Window::new(shown) else { return };
    let before = window.frame();
    near(before.pixel(25, 25), [255, 0, 0]);
    near(before.pixel(75, 75), [255, 0, 0]);
    canvas.draw(|painter| painter.rect(Rect::new(0.0, 0.0, 32.0, 32.0), 0.0, BLUE));
    let after = window.frame();
    near(after.pixel(25, 25), [0, 0, 255]);
    near(after.pixel(75, 75), [255, 0, 0]);
    near(after.pixel(75, 25), [255, 0, 0]);
}

#[test]
fn from_far_away_it_is_what_its_pixels_are_together_as_light() {
    let canvas = Canvas::new(256, 256);
    let stripes = |color: Color| {
        canvas.draw(|painter| {
            painter.rect(Rect::new(0.0, 0.0, 256.0, 256.0), 0.0, Color::BLACK);
            (0..128).for_each(|line| painter.rect(Rect::new(line as f32 * 2.0, 0.0, 1.0, 256.0), 0.0, color));
        });
    };
    stripes(Color::WHITE);
    let shown = drawn_by(Screen(screen(Cover::shown(&canvas, 256, 256), false), 0.2, Color::BLACK));
    let Some(mut window) = Window::new(shown) else { return };
    near(window.frame().pixel(50, 50), [188, 188, 188]);
    stripes(RED);
    near(window.frame().pixel(50, 50), [188, 0, 0]);
}

#[test]
fn what_is_partly_clear_is_as_bright_as_it_was_drawn() {
    let canvas = Canvas::new(64, 64);
    canvas.draw(|painter| painter.rect(Rect::new(0.0, 0.0, 64.0, 64.0), 0.0, RED.with_alpha(0.5)));
    let shown = drawn_by(Screen(screen(Cover::shown(&canvas, 64, 64), true), 1.0, Color::BLACK));
    let Some(mut window) = Window::new(shown) else { return };
    near(window.frame().pixel(50, 50), [188, 0, 0]);
}

#[test]
fn a_model_can_be_shown_on_another() {
    let block = Surface { unlit: true, ..BLUE.into() };
    let block: Arc<Model> = Arc::new(Mesh::default().block(Vec3::splat(-1.0), Vec3::ONE, block).into());
    let view = View { background: RED, ..View::default() };
    let cover = Cover::shown(picture(&block, None, view), 80, 80);
    let Some(mut window) = Window::new(drawn_by(Screen(screen(cover, false), 1.0, Color::BLACK))) else { return };
    let drawn = window.frame();
    near(drawn.pixel(50, 50), [0, 0, 255]);
    near(drawn.pixel(3, 3), [255, 0, 0]);
}

#[test]
fn where_it_is_clear_a_holed_one_is_not_there() {
    let canvas = Canvas::new(64, 64);
    canvas.draw(|painter| painter.rect(Rect::new(0.0, 0.0, 32.0, 64.0), 0.0, RED));
    let shown = drawn_by(Screen(screen(Cover::shown(&canvas, 64, 64).holed(), false), 1.0, BLUE));
    let Some(mut window) = Window::new(shown) else { return };
    let drawn = window.frame();
    near(drawn.pixel(25, 50), [255, 0, 0]);
    near(drawn.pixel(75, 50), [0, 0, 255]);
}

/// One screen in front of another, seen with perspective.
#[derive(Clone)]
struct Room(Arc<Model>, Quat, bool);

impl PartialEq for Room {
    fn eq(&self, other: &Room) -> bool {
        Arc::ptr_eq(&self.0, &other.0) && self.1 == other.1 && self.2 == other.2
    }
}

impl Draws for Room {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let near = Placed { turn: self.1, ..Placed::new(&self.0, self.0.rest()).sized(0.8) };
        let far = Placed::new(&self.0, self.0.rest()).at(Vec3::new(0.5, 0.3, -4.0)).sized(4.0);
        let both = [near, far];
        let camera = Camera::new(Vec3::new(0.4, 0.5, 4.0), Vec3::ZERO);
        Scene { background: Color::BLACK, ..Scene::new(camera, &both[..1 + usize::from(self.2)]) }.draw(gpu, place);
        false
    }
}

fn controls() -> Element<&'static str> {
    let right = column().absolute().margin(Insets { left: 20.0, ..Insets::ZERO }).size(20, 20);
    column().fill().background(BLUE).on_press("beside").child(right.background(RED).on_press("pressed"))
}

/// A model, and where it's seen from and toward.
struct Seen(Model, Vec3, Vec3);

impl PartialEq for Seen {
    fn eq(&self, _: &Seen) -> bool {
        false
    }
}

impl Draws for Seen {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let Seen(model, from, toward) = self;
        let far = from.length() * 100.0;
        let camera = Camera { near: far * 1e-4, far, ..Camera::new(*from, *toward) };
        Scene { background: Color::BLACK, ..Scene::new(camera, &[Placed::new(model, model.rest())]) }.draw(gpu, place);
        false
    }
}

/// Every place where it's seen is pressed as it's seen, and no other.
#[test]
fn a_panel_is_pressed_just_where_it_is_seen_however_its_picture_is_put_on() {
    let Some((device, queue)) = headless() else { return };
    let mut renderer = Renderer::new(device, queue, FORMAT);
    let places = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Vec3::new(x, y, 0.0));
    let spots = [Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::new(1.0, 0.0), Vec2::ZERO];
    let face = |size: f32, spots: [Vec2; 4]| {
        let corner = |(place, spot)| Corner { place: place * size, normal: Vec3::Z, shade: Vec4::ONE, spot };
        let corners: Vec<Corner> = places.into_iter().zip(spots).map(corner).collect();
        Mesh::default().triangles(&corners, &[0, 1, 2, 0, 2, 3], Surface { unlit: true, ..Color::WHITE.into() })
    };
    let mirrored = spots.map(|spot| Vec2::new(1.0 - spot.x, spot.y));
    let (front, middle) = (Vec3::Z * 4.0, Vec3::ZERO);
    let bent = |turn: f32, from: f32| {
        let half = spots.map(|spot| Vec2::new(from + spot.x * 0.5, spot.y));
        face(0.5, half).moved(Mat4::from_rotation_y(turn) * Mat4::from_translation(Vec3::X * (from * 2.0 - 0.5)))
    };
    let lit = Surface { unlit: true, ..Color::WHITE.into() };
    let glass = |pieces, place: fn(Vec2) -> Vec3| Mesh::default().wrapped(pieces, pieces, lit, place);
    let cases = [
        ("as it is", face(1.0, spots), front, middle, true),
        ("mirrored on it", face(1.0, mirrored), front, middle, true),
        ("from the back of that", face(1.0, mirrored), -front, middle, false),
        ("moved by a mirror", face(1.0, spots).moved(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))), front, middle, true),
        ("only its left", face(0.5, spots.map(|spot| Vec2::new(spot.x * 0.5, spot.y))), front, middle, true),
        ("past the camera", face(4.0, spots), Vec3::new(2.5, 0.0, 1.0), Vec3::X * 4.0, true),
        ("in large units", face(1e4, spots), front * 1e4, middle, true),
        ("bent", bent(0.5, 0.0).with(bent(-0.5, 0.5)), front, middle, true),
        ("bulging", glass(8, |spot| bulge(spot, 0.5)), front, middle, true),
        ("bulging from its side", glass(8, |spot| bulge(spot, 0.5)), Vec3::new(3.0, 1.0, 2.0), middle, true),
        (
            "bulging past the camera",
            glass(8, |spot| bulge(spot, 0.5) * 4.0),
            Vec3::new(2.5, 0.0, 2.5),
            Vec3::X * 4.0,
            true,
        ),
        ("rippled, over itself", glass(24, rippled), Vec3::new(3.0, 0.5, 2.0), middle, true),
        ("round", glass(24, round), Vec3::new(3.0, 1.0, 3.0), middle, true),
        ("round from inside", glass(24, round), Vec3::Z * 0.2, Vec3::X, false),
        ("on every side of a ball", Mesh::default().ball(middle, 1.0, lit), front, middle, false),
    ];
    for (name, mesh, from, toward, presses) in cases {
        let computer = Panel::new(40, 40);
        let model = mesh.pictured(&Arc::new(Cover::shown(&computer, 1, 1))).into();
        let page = stack().fill().child(drawn_by(Seen(model, from, toward))).child(panel(&computer).child(controls()));
        let mut ui = Ui::new(Size::new(SIDE as f32, SIDE as f32), page);
        let commands = ui.display_list();
        renderer.draw_pictures(&commands, 1.0, 0.016);
        let picture = renderer.draw_to_pixmap(&commands, &Fonts::default(), SIDE, SIDE, 1.0);
        let mut found = 0;
        for (x, y) in (0..SIDE).step_by(3).flat_map(|y| (0..SIDE).step_by(3).map(move |x| (x, y))) {
            let seen: &[&str] = match picture.pixel(x, y) {
                [250..=255, 0..5, 0..5, _] => &["pressed"],
                [0..5, 0..5, 250..=255, _] => &["beside"],
                [0..5, 0..5, 0..5, _] => &[],
                _ => continue,
            };
            let over = ui.click(Point::new(x as f32 + 0.5, y as f32 + 0.5)).messages;
            assert_eq!(over, if presses { seen } else { &[] }, "{name} at {x}, {y}");
            found += over.len();
        }
        assert_eq!(found > 50, presses, "{name}: {found}");
    }
}

#[test]
fn what_is_on_a_panel_is_pressed_where_its_model_is() {
    let computer = Panel::new(40, 40);
    let model = screen(Cover::shown(&computer, 1, 1), false);
    let Some((device, queue)) = headless() else { return };
    let mut renderer = Renderer::new(device, queue, FORMAT);
    for (turn, both) in [(0.0, false), (0.9, false), (-0.6, true), (3.1, false)] {
        let room = drawn_by(Room(model.clone(), Quat::from_rotation_y(turn) * Quat::from_rotation_x(0.3), both));
        let page = stack().fill().child(room).child(panel(&computer).child(controls()));
        let mut ui = Ui::new(Size::new(SIDE as f32, SIDE as f32), page);
        let commands = ui.display_list();
        renderer.draw_pictures(&commands, 1.0, 0.016);
        let picture = renderer.draw_to_pixmap(&commands, &Fonts::default(), SIDE, SIDE, 1.0);
        let mut found = 0;
        for (x, y) in (0..SIDE).step_by(4).flat_map(|y| (0..SIDE).step_by(4).map(move |x| (x, y))) {
            let wanted = match picture.pixel(x, y) {
                [250..=255, 0..5, 0..5, _] => ["pressed"],
                [0..5, 0..5, 250..=255, _] => ["beside"],
                _ => continue,
            };
            let place = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            let over = ui.click(place).messages;
            // The nearer one is what's pressed of a panel that's seen twice.
            if !both || !over.is_empty() {
                assert_eq!(over, wanted, "turned {turn} at {x}, {y}");
                found += 1;
            }
        }
        assert_eq!(found > 30, turn < 3.0, "turned {turn}: {found}");
    }
}

static BLUE_NOW: AtomicBool = AtomicBool::new(false);

#[test]
fn a_painted_canvas_on_a_model_is_sent_whole_when_it_is_painted_again() {
    let canvas = Canvas::painted((), |painter, _: &()| {
        painter.clear(if BLUE_NOW.load(Ordering::Relaxed) { BLUE } else { RED });
    });
    let shown = drawn_by(Screen(screen(Cover::shown(&canvas, 64, 64), false), 1.0, Color::BLACK));
    let Some(mut window) = Window::new(shown) else { return };
    near(window.frame().pixel(50, 50), [255, 0, 0]);
    BLUE_NOW.store(true, Ordering::Relaxed);
    Picture::from(&canvas).changed();
    near(window.frame().pixel(50, 50), [0, 0, 255]);
}

/// A model, and how far it's turned.
struct Turned(Model, f32);

impl PartialEq for Turned {
    fn eq(&self, _: &Turned) -> bool {
        false
    }
}

impl Draws for Turned {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let model = Placed { turn: Quat::from_rotation_y(self.1), ..Placed::new(&self.0, self.0.rest()) };
        let camera = Camera::new(Vec3::Z * 5.0, Vec3::ZERO).lens(Lens::Flat(2.0));
        Scene { background: Color::BLACK, ..Scene::new(camera, &[model]) }.draw(gpu, place);
        false
    }
}

/// The glass of an old television.
fn bulge(spot: Vec2, by: f32) -> Vec3 {
    let place = (spot - 0.5) * 2.0;
    Vec3::new(place.x, -place.y, by * (1.0 - place.length_squared() * 0.5))
}

fn rippled(spot: Vec2) -> Vec3 {
    Vec3::new(spot.x * 2.0 - 1.0, 1.0 - spot.y * 2.0, (spot.x * 12.0).sin() * 0.3)
}

fn round(spot: Vec2) -> Vec3 {
    let (turn, tilt) = (spot.x * TAU, spot.y * PI);
    Vec3::new(turn.sin() * tilt.sin(), tilt.cos(), turn.cos() * tilt.sin())
}

#[test]
fn one_picture_goes_all_round_a_ball() {
    let canvas = Canvas::new(64, 32);
    canvas.draw(|painter| {
        painter.rect(Rect::new(0.0, 0.0, 64.0, 16.0), 0.0, RED);
        painter.rect(Rect::new(0.0, 16.0, 64.0, 16.0), 0.0, BLUE);
        painter.rect(Rect::new(32.0, 0.0, 32.0, 16.0), 0.0, Color::WHITE);
    });
    let surface = Surface { unlit: true, ..Color::WHITE.into() };
    let ball: Model =
        Mesh::default().wrapped(32, 16, surface, round).pictured(&Arc::new(Cover::shown(&canvas, 64, 32))).into();
    // Its left edge faces the camera, and its right half is to the left of that.
    for (turn, left, right) in [(0.0, [255; 3], [255, 0, 0]), (PI, [255, 0, 0], [255; 3])] {
        let Some(mut window) = Window::new(drawn_by(Turned(ball.clone(), turn))) else { return };
        let drawn = window.frame();
        near(drawn.pixel(35, 35), left);
        near(drawn.pixel(65, 35), right);
        near(drawn.pixel(50, 70), [0, 0, 255]);
        near(drawn.pixel(2, 2), [0, 0, 0]);
    }
}
