//! A room at night with a TV in it. What's drawn and what's made of elements are seen by one camera.

use std::sync::{Arc, LazyLock};

use glam::Vec3;
use guipui::component::{Cx, component};
use guipui::element::{Element, column, row, stack, text};
use guipui::geometry::{Point, Rect};
use guipui::paint::projection::Turn;
use guipui::paint::{Blend, Color, Transform};
use guipui_2d::camera::Camera;
use guipui_2d::frame::Frame;
use guipui_2d::scene::drawn;
use guipui_2d::shape::{area, circle, line, rect};
use guipui_model::element::model;
use guipui_model::mesh::Mesh;
use guipui_model::model::Model;
use guipui_model::stage::View;

use crate::app::Msg;
use crate::kit::pond::{Pond, draw_pond};

pub const CHANNELS: [&str; 3] = ["Pond", "3D", "Quiz"];
/// 450 from top to bottom, and 0, 0 in the middle of the floor's edge.
pub const CAMERA: fn() -> Camera = || Camera::seeing(450.0).toward((0.0, -75.0));
pub const CAT: Point = Point::new(150.0, 66.0);
const TV: Rect = Rect::new(-150.0, -190.0, 280.0, 158.0);
const LAMP: Point = Point::new(265.0, -130.0);
const CASE: Color = Color::srgb(0.1, 0.1, 0.12);
const FUR: Color = Color::srgb(0.95, 0.6, 0.3);
const WOOD: Color = Color::srgb(0.5, 0.32, 0.2);

pub static BLOCKS: LazyLock<Arc<Model>> = LazyLock::new(|| {
    let block = |mesh: Mesh, at: Vec3, color| mesh.block(at - Vec3::splat(0.45), at + Vec3::splat(0.45), color);
    let red = block(Mesh::default(), Vec3::ZERO, Color::srgb(0.9, 0.25, 0.25));
    let blue = block(red, Vec3::X, Color::srgb(0.3, 0.5, 0.95));
    Arc::new(Model::from(block(blue, Vec3::Y, Color::srgb(0.95, 0.8, 0.3))))
});

pub fn draw_walls(frame: &mut Frame, _: &()) {
    frame.background(Color::srgb(0.55, 0.5, 0.62));
    frame.camera(CAMERA());
    frame.draw(rect(Rect::new(-2000.0, 0.0, 4000.0, 400.0), Color::srgb(0.42, 0.3, 0.26)));
    frame.draw(rect(Rect::new(-190.0, -24.0, 360.0, 50.0), WOOD).rounded(4.0));
    frame.draw(line([(LAMP.x, LAMP.y), (LAMP.x, 30.0)], 5.0, Color::srgb(0.3, 0.3, 0.34)));
    frame.draw(area([(LAMP.x - 20.0, LAMP.y - 24.0), (LAMP.x + 20.0, LAMP.y - 24.0)], LAMP.y, Color::WHITE));
    frame.draw(rect(Rect::new(LAMP.x - 32.0, LAMP.y - 8.0, 64.0, 12.0), Color::WHITE).rounded(6.0));
}

/// In front of the TV, which is an element.
pub fn draw_cat(frame: &mut Frame, _: &()) {
    frame.camera(CAMERA());
    let ear = |side: f32| [(CAT.x + side * 20.0, CAT.y - 74.0), (CAT.x + side * 8.0, CAT.y - 58.0)];
    frame.draw(circle((CAT.x, CAT.y), 46.0, Color::BLACK.with_alpha(0.5)).soft());
    frame.draw(line(
        [(CAT.x + 20.0, CAT.y - 6.0), (CAT.x + 52.0, CAT.y - 2.0), (CAT.x + 60.0, CAT.y - 24.0)],
        9.0,
        FUR,
    ));
    frame.draw(rect(Rect::new(CAT.x - 26.0, CAT.y - 44.0, 52.0, 46.0), FUR).rounded(22.0));
    frame.draw(circle((CAT.x, CAT.y - 50.0), 20.0, FUR));
    frame.draw(line(ear(-1.0), 9.0, FUR));
    frame.draw(line(ear(1.0), 9.0, FUR));
}

fn draw_light(frame: &mut Frame, (lamp, channel): &(bool, usize)) {
    frame.background(Color::srgb(0.24, 0.24, 0.4));
    frame.camera(CAMERA());
    let glow = [Color::srgb(0.3, 0.55, 0.75), Color::srgb(0.75, 0.5, 0.5), Color::srgb(0.45, 0.4, 0.8)][*channel];
    frame.draw(circle(TV.center(), 330.0, glow).soft().adds());
    if *lamp {
        frame.draw(circle((LAMP.x, LAMP.y), 300.0, Color::srgb(1.0, 0.8, 0.5)).soft().adds());
    }
}

fn quiz(cx: &mut Cx, _: &()) -> Element<Msg> {
    let said = cx.state("said", || None::<bool>);
    let ask = match said.get() {
        None => "Is this a picture?",
        Some(true) => "It's made of buttons",
        Some(false) => "Right, press away",
    };
    let answer = |words: &'static str, yes: bool| {
        row()
            .key(words)
            .pad_xy(18, 8)
            .radius(8)
            .background(Color::WHITE.with_alpha(0.2))
            .on_press(said.set(Some(yes)))
            .child(text(words).color(Color::WHITE))
    };
    column()
        .fill()
        .gap(14)
        .center_content()
        .background(Color::srgb(0.25, 0.16, 0.5))
        .child(text(ask).font_size(20).color(Color::WHITE))
        .child(row().gap(10).child(answer("Yes", true)).child(answer("No", false)))
}

/// Turned a little, as it stands at an angle.
fn in_its_place(tv: Element<Msg>) -> Element<Msg> {
    let turned = Transform { turn: Turn::across(0.25), ..Transform::NONE };
    CAMERA().show((TV.x, TV.y), tv.size(TV.width, TV.height).radius(10).transform(turned))
}

/// How light it is everywhere, to multiply the rest by. What shines by itself is white in it.
pub fn light(lamp: bool, channel: usize) -> Element<Msg> {
    stack()
        .fill()
        .blend(Blend::Multiply)
        .decorative()
        .child(drawn((lamp, channel), draw_light))
        .child(in_its_place(stack().background(Color::WHITE)))
}

/// An element like any other, and so is what's on it.
pub fn tv(channel: usize) -> Element<Msg> {
    let shown = match channel {
        0 => drawn(Pond { fish: 14 }, draw_pond).label("A pond"),
        1 => model(&BLOCKS, None, View { background: Color::srgb(0.12, 0.1, 0.16), ..View::default() }).label("Blocks"),
        _ => component(quiz, ()),
    };
    in_its_place(stack().key("tv").background(CASE).border(6, CASE).clip().child(shown))
}
