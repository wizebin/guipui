use guipui::event::{Key, KeyChange, PointerEvent, PointerPhase};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::canvas::Painter;

pub const KEYS: [char; 4] = ['w', 'a', 's', 'd'];
const THICKEST: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Dab {
    at: Point,
    width: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sketch {
    strokes: Vec<Vec<Dab>>,
    moved: Point,
    grabbed: Point,
    held: Vec<char>,
}

impl Sketch {
    pub fn draw(&mut self, event: &PointerEvent) {
        if event.phase == PointerPhase::Down {
            self.strokes.push(Vec::new());
        }
        let dab = Dab { at: event.local - self.moved, width: 1.0 + THICKEST * event.pressure * 0.5 };
        if let Some(stroke) = self.strokes.last_mut() {
            stroke.push(dab);
        }
    }

    pub fn shift(&mut self, event: &PointerEvent) {
        if event.phase != PointerPhase::Down {
            self.moved = self.moved + (event.local - self.grabbed);
        }
        self.grabbed = event.local;
    }

    pub fn clear(&mut self) {
        self.strokes.clear();
        self.moved = Point::ZERO;
    }

    pub fn hold(&mut self, change: &KeyChange) {
        let Key::Character(letter) = change.key else { return };
        self.held.retain(|held| *held != letter);
        if change.down {
            self.held.push(letter);
        }
    }

    pub fn holds(&self, letter: char) -> bool {
        self.held.contains(&letter)
    }

    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
    }

    pub fn paint(&self, painter: &mut Painter, color: Color) {
        for stroke in &self.strokes {
            for dab in stroke {
                painter.circle(dab.at + self.moved, dab.width * 0.5, color);
            }
            for pair in stroke.windows(2) {
                let width = (pair[0].width + pair[1].width) * 0.5;
                painter.line(pair[0].at + self.moved, pair[1].at + self.moved, width, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use guipui::event::{Modifiers, PointerButton, PointerId, PointerKind};
    use guipui::geometry::Size;

    use super::*;

    fn event(phase: PointerPhase, x: f32, pressure: f32) -> PointerEvent {
        let position = Point::new(x, 10.0);
        PointerEvent {
            phase,
            cancelled: false,
            pointer: PointerId::MOUSE,
            kind: PointerKind::Pen,
            button: PointerButton::Main,
            clicks: 1,
            pressure,
            position,
            local: position,
            size: Size::new(100.0, 100.0),
            modifiers: Modifiers::default(),
        }
    }

    #[test]
    fn pressing_harder_draws_thicker_and_the_drawing_moves_under_the_pen() {
        let mut sketch = Sketch::default();
        sketch.draw(&event(PointerPhase::Down, 10.0, 0.2));
        sketch.draw(&event(PointerPhase::Move, 20.0, 0.9));
        assert!(sketch.strokes[0][1].width > sketch.strokes[0][0].width);
        sketch.shift(&event(PointerPhase::Down, 50.0, 1.0));
        sketch.shift(&event(PointerPhase::Move, 80.0, 1.0));
        sketch.draw(&event(PointerPhase::Down, 40.0, 1.0));
        assert_eq!(sketch.strokes[1][0].at.x, 10.0);
        sketch.clear();
        assert!(sketch.is_empty());
    }

    #[test]
    fn a_key_shows_while_it_is_held() {
        let mut sketch = Sketch::default();
        let key = Key::Character('w');
        sketch.hold(&KeyChange { key, down: true });
        assert!(sketch.holds('w') && !sketch.holds('a'));
        sketch.hold(&KeyChange { key, down: false });
        assert!(!sketch.holds('w'));
    }
}
