use guipui::event::{Key, Modifiers};
use guipui::platform::is_apple;
use guipui_window::RawKey;

use crate::app::{Jump, Msg, Tool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Busy,
    Control,
    Stage,
}

pub fn command_held(modifiers: Modifiers) -> bool {
    if is_apple() { modifiers.meta } else { modifiers.control }
}

pub fn command(key: &str) -> String {
    if is_apple() { format!("Cmd+{key}") } else { format!("Ctrl+{key}") }
}

fn with_command(key: Key, shift: bool) -> Option<Msg> {
    let Key::Character(letter) = key else { return None };
    Some(match (letter, shift) {
        ('z', false) => Msg::Undo,
        ('z', true) | ('y', false) => Msg::Redo,
        ('c', false) => Msg::CopyFrames,
        ('x', false) => Msg::CutFrames,
        ('v', false) => Msg::PasteFrames,
        ('d', false) => Msg::DuplicateFrames,
        ('n', false) => Msg::New,
        ('o', false) => Msg::Open,
        ('s', false) => Msg::Save,
        ('s', true) => Msg::SaveAs,
        ('e', false) => Msg::Export,
        _ => return None,
    })
}

fn repeats(message: &Msg) -> bool {
    matches!(
        message,
        Msg::Undo | Msg::Redo | Msg::Jump(_) | Msg::SizeBy(_) | Msg::Zoom { .. } | Msg::MoveFrame(_) | Msg::HoldBy(_)
    )
}

pub fn message_for(key: RawKey, modifiers: Modifiers, repeat: bool, place: Place) -> Option<Msg> {
    let RawKey::Known(key) = key else { return None };
    if place == Place::Busy {
        return None;
    }
    let shift = modifiers.shift;
    let message = if command_held(modifiers) {
        with_command(key, shift)?
    } else if modifiers.alt || modifiers.control || modifiers.meta {
        match key {
            Key::Left if modifiers.alt => Msg::MoveFrame(-1),
            Key::Right if modifiers.alt => Msg::MoveFrame(1),
            _ => return None,
        }
    } else {
        match (key, shift) {
            (Key::Character('b'), false) => Msg::Tool(Tool::Pen),
            (Key::Character('e'), false) => Msg::Tool(Tool::Eraser),
            (Key::Character('g'), false) => Msg::Tool(Tool::Fill),
            (Key::Character('i'), false) => Msg::Tool(Tool::Picker),
            (Key::Character('h'), false) => Msg::Tool(Tool::Hand),
            (Key::Character('['), false) => Msg::SizeBy(-1.0),
            (Key::Character(']'), false) => Msg::SizeBy(1.0),
            (Key::Character(','), false) => Msg::Jump(Jump::Back),
            (Key::Character('.'), false) => Msg::Jump(Jump::On),
            (Key::Character(','), true) => Msg::HoldBy(-1),
            (Key::Character('.'), true) => Msg::HoldBy(1),
            (Key::Left, false) if place == Place::Stage => Msg::Jump(Jump::Back),
            (Key::Right, false) if place == Place::Stage => Msg::Jump(Jump::On),
            (Key::Home, false) => Msg::Jump(Jump::First),
            (Key::End, false) => Msg::Jump(Jump::Last),
            (Key::Character('p'), false) => Msg::TogglePlay,
            (Key::Character('l'), false) => Msg::ToggleLoop,
            (Key::Character('o'), false) => Msg::ToggleOnion,
            (Key::Character('n'), false) => Msg::AddFrame,
            (Key::Backspace | Key::Delete, false) => Msg::ClearDrawing,
            (Key::Backspace | Key::Delete, true) => Msg::DeleteFrames,
            (Key::Character('0'), false) => Msg::ZoomFit,
            (Key::Character('1'), false) => Msg::ZoomWhole,
            (Key::Character('='), _) => Msg::Zoom { closer: true },
            (Key::Character('-'), _) => Msg::Zoom { closer: false },
            _ => return None,
        }
    };
    (!repeat || repeats(&message)).then_some(message)
}
