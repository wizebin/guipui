//! Game controllers.

use guipui::event::{Direction, Event};
use guipui::geometry::Point;

#[cfg_attr(feature = "controllers", path = "pad/found.rs")]
#[cfg_attr(not(feature = "controllers"), path = "pad/none.rs")]
pub(crate) mod reader;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(not(feature = "controllers"), allow(dead_code))]
pub(crate) enum Lean {
    LeftAcross,
    LeftUp,
    RightAcross,
    RightUp,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(feature = "controllers"), allow(dead_code))]
pub(crate) enum Moved {
    Down(PadButton),
    Up(PadButton),
    Leant(Lean, f32),
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    Up,
    Down,
    Left,
    Right,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    LeftStick,
    RightStick,
    Select,
    Start,
    Home,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub id: usize,
    pub name: String,
    pub buttons: Vec<PadButton>,
    pub left: Point,
    pub right: Point,
    pub left_trigger: f32,
    pub right_trigger: f32,
}

impl Pad {
    pub fn is_down(&self, button: PadButton) -> bool {
        self.buttons.contains(&button)
    }
}

/// The usual thing for a button to do, for `Window::pad_events`.
pub fn usual(button: PadButton) -> Option<Event> {
    Some(match button {
        PadButton::South => Event::Activate,
        PadButton::East => Event::Back,
        PadButton::North => Event::Menu,
        PadButton::Up => Event::Nav(Direction::Up),
        PadButton::Down => Event::Nav(Direction::Down),
        PadButton::Left => Event::Nav(Direction::Left),
        PadButton::Right => Event::Nav(Direction::Right),
        _ => return None,
    })
}
