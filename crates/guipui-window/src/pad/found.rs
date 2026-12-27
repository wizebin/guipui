use gilrs::{Axis, Button, EventType, Gamepad, Gilrs};
use guipui::geometry::Point;

use crate::pad::{Lean, Moved, Pad, PadButton};

const BUTTONS: [(Button, PadButton); 17] = [
    (Button::South, PadButton::South),
    (Button::East, PadButton::East),
    (Button::West, PadButton::West),
    (Button::North, PadButton::North),
    (Button::DPadUp, PadButton::Up),
    (Button::DPadDown, PadButton::Down),
    (Button::DPadLeft, PadButton::Left),
    (Button::DPadRight, PadButton::Right),
    (Button::LeftTrigger, PadButton::LeftShoulder),
    (Button::RightTrigger, PadButton::RightShoulder),
    (Button::LeftTrigger2, PadButton::LeftTrigger),
    (Button::RightTrigger2, PadButton::RightTrigger),
    (Button::LeftThumb, PadButton::LeftStick),
    (Button::RightThumb, PadButton::RightStick),
    (Button::Select, PadButton::Select),
    (Button::Start, PadButton::Start),
    (Button::Mode, PadButton::Home),
];

const LEANS: [(Axis, Lean); 4] = [
    (Axis::LeftStickX, Lean::LeftAcross),
    (Axis::LeftStickY, Lean::LeftUp),
    (Axis::RightStickX, Lean::RightAcross),
    (Axis::RightStickY, Lean::RightUp),
];

fn pad_of(id: usize, pad: &Gamepad<'_>) -> Pad {
    let stick = |across, up| Point::new(pad.value(across), -pad.value(up));
    let pulled = |button| pad.button_data(button).map_or(0.0, |data| data.value());
    Pad {
        id,
        name: pad.name().to_owned(),
        buttons: BUTTONS.iter().filter(|(theirs, _)| pad.is_pressed(*theirs)).map(|(_, ours)| *ours).collect(),
        left: stick(Axis::LeftStickX, Axis::LeftStickY),
        right: stick(Axis::RightStickX, Axis::RightStickY),
        left_trigger: pulled(Button::LeftTrigger2),
        right_trigger: pulled(Button::RightTrigger2),
    }
}

fn ours<Theirs: PartialEq, Ours: Copy>(known: &[(Theirs, Ours)], theirs: &Theirs) -> Option<Ours> {
    known.iter().find(|(own, _)| own == theirs).map(|(_, ours)| *ours)
}

pub struct Pads(Gilrs);

impl Pads {
    pub fn open() -> Option<Pads> {
        Gilrs::new().ok().map(Pads)
    }

    pub fn moved(&mut self) -> Option<Moved> {
        loop {
            let event = self.0.next_event()?.event;
            log::debug!("pad: {event:?}");
            let moved = match event {
                EventType::ButtonPressed(button, _) => ours(&BUTTONS, &button).map(Moved::Down),
                EventType::ButtonReleased(button, _) => ours(&BUTTONS, &button).map(Moved::Up),
                EventType::AxisChanged(axis, value, _) => ours(&LEANS, &axis).map(|lean| Moved::Leant(lean, value)),
                EventType::Disconnected => Some(Moved::Gone),
                _ => None,
            };
            if moved.is_some() {
                return moved;
            }
        }
    }

    pub fn connected(&self) -> Vec<Pad> {
        self.0.gamepads().map(|(id, pad)| pad_of(id.into(), &pad)).collect()
    }

    pub fn any(&self) -> bool {
        self.0.gamepads().next().is_some()
    }
}
