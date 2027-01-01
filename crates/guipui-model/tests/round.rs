//! Parts of a page on round and bent models, used where a GPU would draw them.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Vec2, Vec3};
use guipui::element::{Element, column, panel, scroll, stack};
use guipui::event::{Event, PointerEvent, PointerId, PointerKind};
use guipui::geometry::{Insets, Point, Size};
use guipui::paint::Color;
use guipui::paint::panel::Panel;
use guipui::ui::Ui;
use guipui_model::cover::Cover;
use guipui_model::mesh::Mesh;
use guipui_model::model::Model;
use guipui_model::scene::{Camera, Placed, Scene};
use guipui_wgpu::draws::{Draws, FORMAT, Gpu, Place, drawn_by};
use guipui_wgpu::{Renderer, headless};

const ROOM: Size = Size { width: 400.0, height: 400.0 };

struct World(Vec<Model>, Camera);

impl PartialEq for World {
    fn eq(&self, _: &World) -> bool {
        false
    }
}

impl Draws for World {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let models: Vec<Placed> = self.0.iter().map(|model| Placed::new(model, model.rest())).collect();
        Scene::new(self.1, &models).draw(gpu, place);
        false
    }
}

fn worn(mesh: Mesh, screen: &Panel) -> Model {
    mesh.pictured(&Arc::new(Cover::shown(screen, 16, 16))).into()
}

/// None where there's no GPU.
fn page<M: Clone + 'static>(world: World, panels: impl IntoIterator<Item = Element<M>>) -> Option<Ui<M>> {
    let (device, queue) = headless()?;
    let mut ui = Ui::new(ROOM, stack().fill().child(drawn_by(world)).children(panels));
    let commands = ui.display_list();
    Renderer::new(device, queue, FORMAT).draw_pictures(&commands, 1.0, 0.016);
    Some(ui)
}

fn mouse<M: Clone + 'static>(ui: &mut Ui<M>, press: bool, x: f32, y: f32) -> Vec<M> {
    let (pointer, position, kind) = (PointerId::MOUSE, Point::new(x, y), PointerKind::Mouse);
    let event = if press {
        Event::PointerDown { pointer, position, kind }
    } else {
        Event::PointerMove { pointer, position, kind }
    };
    ui.handle(event).messages
}

/// The picture's sides meet in front.
fn round(spot: Vec2) -> Vec3 {
    let (turn, tilt) = (spot.x * TAU, spot.y * PI);
    Vec3::new(turn.sin() * tilt.sin(), tilt.cos(), turn.cos() * tilt.sin())
}

fn front() -> Camera {
    Camera::new(Vec3::Z * 4.0, Vec3::ZERO)
}

#[test]
fn a_drag_goes_over_where_the_sides_of_a_ball_meet() {
    let screen = Panel::new(960, 480);
    let ball = worn(Mesh::default().wrapped(24, 12, Color::WHITE, round), &screen);
    let pad = column().absolute().margin(Insets { left: 860.0, ..Insets::ZERO }).size(100, 480);
    let pad = panel(&screen).child(column().fill().child(pad.on_pointer(|event: &PointerEvent| event.local.x)));
    let Some(mut ui) = page(World(vec![ball], front()), [pad]) else { return };
    let start = mouse(&mut ui, true, 190.0, 200.0)[0];
    let end = mouse(&mut ui, false, 210.0, 200.0)[0];
    assert!(start < 100.0 && end > 100.0 && end < 130.0, "{start} then {end}");
}

/// Half of a wall that goes round whoever looks.
fn wall(pieces: u32, away: f32) -> Mesh {
    Mesh::default().wrapped(pieces, 4, Color::WHITE, move |spot| {
        let turn = (spot.x - 0.5) * PI;
        Vec3::new(turn.sin() * away, (0.5 - spot.y) * 2.0 * away, -turn.cos() * away)
    })
}

fn inside() -> Camera {
    Camera::new(Vec3::ZERO, -Vec3::Z)
}

#[test]
fn what_is_in_front_of_a_wall_that_goes_round_is_pressed() {
    let (far, near) = (Panel::new(400, 400), Panel::new(100, 100));
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Vec3::new(x, y, -3.0));
    let sign = worn(Mesh::default().face(&corners, Color::WHITE), &near);
    let on = |screen: &Panel, said: &'static str| panel(screen).child(column().fill().on_press(said));
    for turned in [false, true] {
        let mut models = vec![worn(wall(16, 5.0), &far), sign.clone()];
        if turned {
            models.reverse();
        }
        let Some(mut ui) = page(World(models, inside()), [on(&far, "wall"), on(&near, "sign")]) else { return };
        assert_eq!(ui.click(Point::new(200.0, 200.0)).messages, ["sign"]);
        assert_eq!(ui.click(Point::new(20.0, 200.0)).messages, ["wall"]);
    }
}

#[test]
fn a_wheel_goes_as_far_however_many_pieces_a_wall_is_in() {
    let scrolled = |pieces: u32| {
        let screen = Panel::new(400, 400);
        let rows = scroll().key("list").fill().children((0..100).map(|_| column().height(50)));
        let world = World(vec![worn(wall(pieces, 2.0), &screen)], inside());
        let mut ui: Ui<()> = page(world, [panel(&screen).child(rows)])?;
        let delta = Point::new(0.0, 50.0);
        ui.handle(Event::Scroll { position: Point::new(200.0, 200.0), delta });
        ui.tick(1.0);
        Some(ui.scroll_offset("list"))
    };
    let Some(few) = scrolled(8) else { return };
    assert!(few > 15.0 && few < 27.0, "{few}");
    for pieces in [16, 64] {
        let many = scrolled(pieces).unwrap();
        assert!((many - few).abs() < few * 0.15, "{many} for {pieces}, {few} for 8");
    }
}
