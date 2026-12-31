//! Game controllers.

use guipui::event::{Direction, Event};
use guipui::geometry::Point;

#[cfg_attr(all(feature = "controllers", not(any(target_os = "ios", target_os = "android"))), path = "pad/found.rs")]
#[cfg_attr(all(feature = "controllers", any(target_os = "ios", target_os = "android")), path = "pad/phone.rs")]
#[cfg_attr(not(feature = "controllers"), path = "pad/none.rs")]
pub(crate) mod reader;
#[cfg(any(test, all(feature = "controllers", any(target_os = "ios", target_os = "android"))))]
pub(crate) mod told;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(not(feature = "controllers"), allow(dead_code, reason = "nothing else makes them"))]
pub(crate) enum Lean {
    LeftAcross,
    LeftUp,
    RightAcross,
    RightUp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(feature = "controllers"), allow(dead_code, reason = "nothing else makes them"))]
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

/// What was done to a controller for it to have gone from one to the other.
#[cfg_attr(
    not(all(feature = "controllers", any(target_os = "ios", target_os = "android"))),
    allow(dead_code, reason = "nothing else makes them")
)]
pub(crate) fn moves(before: &Pad, now: &Pad) -> Vec<Moved> {
    let let_go = before.buttons.iter().filter(|button| !now.is_down(**button)).map(|button| Moved::Up(*button));
    let pressed = now.buttons.iter().filter(|button| !before.is_down(**button)).map(|button| Moved::Down(*button));
    let leans = [
        (Lean::LeftAcross, before.left.x, now.left.x),
        (Lean::LeftUp, -before.left.y, -now.left.y),
        (Lean::RightAcross, before.right.x, now.right.x),
        (Lean::RightUp, -before.right.y, -now.right.y),
    ];
    let leant = leans.into_iter().filter(|(_, was, is)| was != is).map(|(lean, _, is)| Moved::Leant(lean, is));
    let_go.chain(pressed).chain(leant).collect()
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

#[cfg(test)]
mod tests {
    use guipui::geometry::Point;

    use super::{Lean, Moved, Pad, PadButton, moves};

    #[test]
    fn what_was_done_to_a_controller_is_what_differs() {
        let resting = Pad::default();
        let held = Pad { buttons: vec![PadButton::South], left: Point::new(0.0, -1.0), ..Pad::default() };
        assert_eq!(moves(&resting, &held), [Moved::Down(PadButton::South), Moved::Leant(Lean::LeftUp, 1.0)]);
        assert_eq!(moves(&held, &held), []);
        let other = Pad { buttons: vec![PadButton::East], ..Pad::default() };
        let done = [Moved::Up(PadButton::South), Moved::Down(PadButton::East), Moved::Leant(Lean::LeftUp, 0.0)];
        assert_eq!(moves(&held, &other), done);
    }
}
