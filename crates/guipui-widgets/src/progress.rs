//! How far something has got, or how loud it is.

use std::f32::consts::TAU;

use guipui::access::Role;
use guipui::element::{Element, painted, row, stack, text};
use guipui::geometry::Point;
use guipui::paint::canvas::{Painter, Path};
use guipui::paint::{Color, Transform};
use guipui::style::{Align, Length};

use crate::theme::{Theme, Tint};

const SWEEP: f32 = 0.35;
const SWEEP_SECONDS: f32 = 1.6;
const TURN_SECONDS: f32 = 0.9;
const TOP: f32 = -0.25;

/// How much of something is done, from 0 to 1, or None when nobody can say. `label` is what it's called, to a screen
/// reader.
pub fn progress_bar<M: Clone>(theme: &Theme, done: Option<f32>, label: impl Into<String>) -> Element<M> {
    let track = stack()
        .width(Length::Fill(1.0))
        .height(8)
        .radius(4)
        .background(theme.line)
        .clip()
        .role(Role::Progress)
        .label(label);
    let fill = row().height(8).radius(4).background(theme.accent).align_x(Align::Start);
    match done.map(|done| done.clamp(0.0, 1.0)) {
        Some(done) => track.value(done).child(fill.width(Length::Parent(done))),
        // Squeezed about a point that moves from end to end, as a motion can't tell how wide its element is.
        None => track.child(fill.width(Length::Fill(1.0)).motion(|input| {
            let swing = (input.time / SWEEP_SECONDS * TAU).cos();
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
        let steps = ((to - from).abs() * TAU * radius.sqrt() * 2.0).ceil().max(2.0) as usize;
        let mut path = Path::new();
        for step in 0..=steps {
            let (sin, cos) = ((from + (to - from) * step as f32 / steps as f32) * TAU).sin_cos();
            let point = Point::new(middle.x + cos * radius, middle.y + sin * radius);
            if step == 0 { path.move_to(point) } else { path.line_to(point) }
        }
        painter.stroke(&path, ring.width, color);
    };
    stroke(0.0, 1.0, ring.track);
    if ring.to > ring.from {
        stroke(ring.from, ring.to, ring.color);
    }
}

/// The same as a ring, with how much in it when there's room.
pub fn progress_ring<M: Clone>(theme: &Theme, done: f32, side: f32, label: impl Into<String>) -> Element<M> {
    let done = done.clamp(0.0, 1.0);
    let ring = Ring { from: TOP, to: TOP + done, width: (side * 0.1).max(3.0), color: theme.accent, track: theme.line };
    let percent = text(format!("{:.0}%", done * 100.0)).font_size(side * 0.22).weight(600).color(theme.text);
    stack()
        .size(side, side)
        .shrink(0)
        .role(Role::Progress)
        .label(label)
        .value(done)
        .child(painted(ring, paint_ring))
        .child((side >= 48.0).then(|| percent.center_self()))
}

/// Turns for as long as it's shown.
pub fn spinner<M: Clone>(theme: &Theme, side: f32, name: &str) -> Element<M> {
    let width = (side * 0.12).max(2.0);
    let ring = Ring { from: 0.0, to: 0.28, width, color: theme.accent, track: theme.line };
    painted(ring, paint_ring).size(side, side).shrink(0).label(name).motion(|input| {
        let rotate = (input.time / TURN_SECONDS).fract() * TAU;
        Transform { rotate, ..Transform::default() }
    })
}

/// How loud, full or strong something is just now, from 0 to 1. It turns yellow and then red near the top.
pub fn level_meter<M: Clone>(theme: &Theme, level: f32, label: impl Into<String>) -> Element<M> {
    let level = level.clamp(0.0, 1.0);
    let tint = match level {
        level if level > 0.9 => Tint::Bad.color(theme),
        level if level > 0.7 => Tint::Warning.color(theme),
        _ => Tint::Good.color(theme),
    };
    let fill = row().height(8).radius(4).background(tint).align_x(Align::Start).width(Length::Parent(level));
    stack()
        .width(Length::Fill(1.0))
        .height(8)
        .radius(4)
        .background(theme.line)
        .clip()
        .role(Role::Meter)
        .label(label)
        .value(level)
        .child(fill)
}
