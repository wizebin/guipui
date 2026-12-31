use guipui::access::Role;
use guipui::element::{Element, MotionInput, column, stack};
use guipui::geometry::{Insets, Point};
use guipui::paint::{Color, Pose, Transform};
use guipui::style::{Align, Justify};

pub const BLUE: Color = Color::hex(0x3b_82f6);
pub const PINK: Color = Color::hex(0xec_4899);
const INK: Color = Color::hex(0x14_161c);

/// Sizes are parts of the whole, which is as wide as it's tall.
const WINDOW: f32 = 0.66;
const CORNER: f32 = 0.18;
const EYE: f32 = 0.32;
const PUPIL: f32 = 0.15;
/// How far off the pointer is when the eyes have turned half of the way.
const NEAR: f32 = 80.0;

fn looking(input: &MotionInput, pupil: f32, reach: f32, idly: Point) -> Pose {
    let middle = Point::new(pupil * 0.5, pupil * 0.5);
    let toward = input.pointer.map_or(idly, |at| at - middle);
    let far = toward.length();
    let along = if far > 0.0 { reach * far / (far + NEAR) / far } else { 0.0 };
    let along = if input.pointer.is_none() { reach } else { along };
    Transform { translate: Point::new(toward.x * along, toward.y * along), ..Transform::default() }.settled()
}

fn window<M: Clone>(size: f32, color: Color, at: f32, idly: Point) -> Element<M> {
    let (eye, pupil) = (size * EYE, size * PUPIL);
    let reach = (eye - pupil) * 0.42;
    let dot = column().size(pupil, pupil).radius(pupil * 0.5).background(INK);
    let white = column()
        .size(eye, eye)
        .radius(eye * 0.5)
        .background(Color::WHITE)
        .align(Align::Center)
        .justify(Justify::Center)
        .child(dot.motion(move |input| looking(input, pupil, reach, idly)));
    column()
        .absolute()
        .margin(Insets { left: at, top: at, ..Insets::ZERO })
        .size(size * WINDOW, size * WINDOW)
        .radius(size * CORNER)
        .background(color)
        .align(Align::Center)
        .justify(Justify::Center)
        .child(white)
}

/// Two windows with an eye each. They watch the pointer, or else each other.
pub fn logo<M: Clone>(size: f32) -> Element<M> {
    let across = 0.7;
    stack()
        .size(size, size)
        .role(Role::Image)
        .label("guipui")
        .child(window(size, BLUE, 0.0, Point::new(across, across)))
        .child(window(size, PINK, size * (1.0 - WINDOW), Point::new(-across, -across)))
}
