//! What every window host shares: focus keys, repeats, the clipboard and system fonts.

#[cfg(not(target_arch = "wasm32"))]
pub mod clipboard;
#[cfg(any(target_os = "macos", windows))]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod kinds;

use guipui::event::{Direction, Event, Key};

pub const REPEAT_DELAY: f32 = 0.35;
pub const REPEAT_EVERY: f32 = 0.09;
pub const STICK_THRESHOLD: f32 = 0.5;
pub const STICK_SCROLL: f32 = 1400.0;
pub const STICK_SLACK: f32 = 0.15;
pub const LINE_PIXELS: f32 = 40.0;

pub fn default_families() -> Vec<String> {
    let families = [
        "Inter",
        "SF Pro Text",
        "System Font",
        "Helvetica Neue",
        "Segoe UI",
        "Noto Sans",
        "Cantarell",
        "DejaVu Sans",
        "Arial",
    ];
    families.map(str::to_owned).to_vec()
}

pub fn steer(key: Key) -> Option<Event> {
    match key {
        Key::Up => Some(Event::Nav(Direction::Up)),
        Key::Down => Some(Event::Nav(Direction::Down)),
        Key::Left => Some(Event::Nav(Direction::Left)),
        Key::Right => Some(Event::Nav(Direction::Right)),
        Key::Enter => Some(Event::Activate),
        Key::Escape => Some(Event::Back),
        _ => None,
    }
}

pub fn leaning(across: f32, up: f32) -> Option<Direction> {
    if up > STICK_THRESHOLD {
        Some(Direction::Up)
    } else if up < -STICK_THRESHOLD {
        Some(Direction::Down)
    } else if across < -STICK_THRESHOLD {
        Some(Direction::Left)
    } else if across > STICK_THRESHOLD {
        Some(Direction::Right)
    } else {
        None
    }
}

#[derive(Default)]
pub struct Held {
    direction: Option<Direction>,
    wait: f32,
}

impl Held {
    pub fn step(&mut self, direction: Option<Direction>, seconds: f32, moved: bool) -> Option<Direction> {
        if direction != self.direction {
            *self = Held { direction, wait: REPEAT_DELAY };
            return direction.filter(|_| !moved);
        }
        self.wait -= seconds;
        if self.direction.is_some() && self.wait <= 0.0 {
            self.wait = REPEAT_EVERY;
            return self.direction;
        }
        None
    }

    pub fn press(&mut self, direction: Direction) {
        *self = Held { direction: Some(direction), wait: REPEAT_DELAY };
    }
}

#[cfg(test)]
mod tests {
    use guipui::event::Direction;

    use super::{Held, REPEAT_DELAY, REPEAT_EVERY, leaning};

    #[test]
    fn a_held_direction_moves_once_then_waits_then_repeats() {
        let mut held = Held::default();
        let down = Some(Direction::Down);
        assert_eq!(held.step(down, 0.016, false), down, "at once when first held");
        assert_eq!(held.step(down, REPEAT_DELAY * 0.5, false), None, "not again until it has been held a while");
        assert_eq!(held.step(down, REPEAT_DELAY * 0.6, false), down);
        assert_eq!(held.step(down, REPEAT_EVERY * 0.5, false), None);
        assert_eq!(held.step(down, REPEAT_EVERY * 0.6, false), down, "then steadily");
        assert_eq!(held.step(None, 0.016, false), None);
        assert_eq!(held.step(down, 0.016, true), None, "a host that moved on the press itself isn't moved twice");
    }

    #[test]
    fn a_stick_must_lean_well_over_to_count() {
        assert_eq!(leaning(0.2, 0.3), None);
        assert_eq!(leaning(0.0, 0.9), Some(Direction::Up));
        assert_eq!(leaning(-0.8, 0.1), Some(Direction::Left));
    }
}
