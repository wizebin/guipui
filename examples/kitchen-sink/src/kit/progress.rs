use guipui::access::Role;
use guipui::element::{Element, painted, row, stack, text};
use guipui::geometry::Point;
use guipui::paint::canvas::{Painter, Path};
use guipui::paint::{Color, Transform};
use guipui::style::{Align, Length};
use guipui_widgets::theme::Theme;

use crate::kit::icon::arc;

const SWEEP: f32 = 0.35;
const SWEEP_SECONDS: f32 = 1.6;
const TURN_SECONDS: f32 = 0.9;
const TOP: f32 = -0.25;

pub fn progress_bar<M>(theme: &Theme, done: Option<f32>, label: impl Into<String>) -> Element<M> {
    let track = stack()
        .width(Length::Fill(1.0))
        .height(8)
        .radius(4)
        .background(theme.line)
        .clip()
        .role(Role::Slider)
        .label(label);
    let fill = row().height(8).radius(4).background(theme.accent).align_x(Align::Start);
    match done.map(|done| done.clamp(0.0, 1.0)) {
        Some(done) => track.value(done).child(fill.width(Length::Parent(done))),
        // Squeezed about a point that moves from end to end, as a motion can't tell how wide its element is.
        None => track.child(fill.width(Length::Fill(1.0)).motion(|input| {
            let swing = (input.time / SWEEP_SECONDS * std::f32::consts::TAU).cos();
            let origin = Point::new(0.5 - swing * 0.5, 0.5);
            Transform { origin, scale: Point::new(SWEEP, 1.0), ..Transform::default() }
        })),
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Ring {
    from: f32,
    to: f32,
    width: f32,
    color: Color,
    track: Color,
}

fn paint_ring(painter: &mut Painter, ring: &Ring) {
    let size = painter.size();
    let middle = Point::new(size.width * 0.5, size.height * 0.5);
    let radius = (size.width.min(size.height) - ring.width) * 0.5;
    let mut stroke = |from: f32, to: f32, color: Color| {
        let mut path = Path::new();
        for (index, point) in arc(middle, radius, from, to).into_iter().enumerate() {
            if index == 0 { path.move_to(point) } else { path.line_to(point) }
        }
        painter.stroke(&path, ring.width, color);
    };
    stroke(0.0, 1.0, ring.track);
    if ring.to > ring.from {
        stroke(ring.from, ring.to, ring.color);
    }
}

pub fn progress_ring<M>(theme: &Theme, done: f32, side: f32, label: impl Into<String>) -> Element<M> {
    let done = done.clamp(0.0, 1.0);
    let ring = Ring { from: TOP, to: TOP + done, width: (side * 0.1).max(3.0), color: theme.accent, track: theme.line };
    let percent = text(format!("{:.0}%", done * 100.0)).font_size(side * 0.22).weight(600).color(theme.text);
    stack()
        .size(side, side)
        .shrink(0)
        .role(Role::Slider)
        .label(label)
        .value(done)
        .child(painted(ring, paint_ring))
        .child((side >= 48.0).then(|| percent.center_self()))
}

pub fn spinner<M>(theme: &Theme, side: f32) -> Element<M> {
    let width = (side * 0.12).max(2.0);
    let ring = Ring { from: 0.0, to: 0.28, width, color: theme.accent, track: theme.line };
    painted(ring, paint_ring).size(side, side).shrink(0).label("Busy").motion(|input| {
        let rotate = (input.time / TURN_SECONDS).fract() * std::f32::consts::TAU;
        Transform { rotate, ..Transform::default() }
    })
}
