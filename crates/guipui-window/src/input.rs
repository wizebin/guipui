use std::collections::HashSet;

use guipui::event::{Key, PointerButton};
use guipui::geometry::Point;
use guipui::platform::Cursor;
use guipui_host::LINE_PIXELS;
use winit::cursor::CursorIcon;
use winit::dpi::PhysicalPosition;
use winit::event::{
    ButtonSource, ElementState, Force, KeyEvent, MouseButton, MouseScrollDelta, PointerKind as WindowPointer,
    PointerSource, WindowEvent,
};
use winit::keyboard::{Key as WindowKey, KeyCode, NamedKey, PhysicalKey};

use crate::{RawButton, RawInput, RawKey, RawTouch};

pub fn named_key(key: &WindowKey) -> Option<Key> {
    let WindowKey::Named(named) = key else { return None };
    match named {
        NamedKey::Backspace => Some(Key::Backspace),
        NamedKey::Delete => Some(Key::Delete),
        NamedKey::Enter => Some(Key::Enter),
        NamedKey::Tab => Some(Key::Tab),
        NamedKey::Escape => Some(Key::Escape),
        NamedKey::ArrowLeft => Some(Key::Left),
        NamedKey::ArrowRight => Some(Key::Right),
        NamedKey::ArrowUp => Some(Key::Up),
        NamedKey::ArrowDown => Some(Key::Down),
        NamedKey::Home => Some(Key::Home),
        NamedKey::End => Some(Key::End),
        NamedKey::PageUp => Some(Key::PageUp),
        NamedKey::PageDown => Some(Key::PageDown),
        NamedKey::F1 => Some(Key::Function(1)),
        NamedKey::F2 => Some(Key::Function(2)),
        NamedKey::F3 => Some(Key::Function(3)),
        NamedKey::F4 => Some(Key::Function(4)),
        NamedKey::F5 => Some(Key::Function(5)),
        NamedKey::F6 => Some(Key::Function(6)),
        NamedKey::F7 => Some(Key::Function(7)),
        NamedKey::F8 => Some(Key::Function(8)),
        NamedKey::F9 => Some(Key::Function(9)),
        NamedKey::F10 => Some(Key::Function(10)),
        NamedKey::F11 => Some(Key::Function(11)),
        NamedKey::F12 => Some(Key::Function(12)),
        NamedKey::F13 => Some(Key::Function(13)),
        NamedKey::F14 => Some(Key::Function(14)),
        NamedKey::F15 => Some(Key::Function(15)),
        NamedKey::F16 => Some(Key::Function(16)),
        NamedKey::F17 => Some(Key::Function(17)),
        NamedKey::F18 => Some(Key::Function(18)),
        NamedKey::F19 => Some(Key::Function(19)),
        NamedKey::F20 => Some(Key::Function(20)),
        NamedKey::F21 => Some(Key::Function(21)),
        NamedKey::F22 => Some(Key::Function(22)),
        NamedKey::F23 => Some(Key::Function(23)),
        NamedKey::F24 => Some(Key::Function(24)),
        _ => None,
    }
}

/// A key as something to hold, whatever it types.
pub fn held_key(event: &KeyEvent) -> Option<Key> {
    match raw_key(event) {
        RawKey::Known(key) => Some(key),
        _ => None,
    }
}

pub fn other_button(button: MouseButton) -> PointerButton {
    match button {
        MouseButton::Left => PointerButton::Main,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Back => PointerButton::Back,
        MouseButton::Forward => PointerButton::Forward,
        other => PointerButton::Other(other as u16),
    }
}

/// winit's wheel is positive scrolling up; guipui's is positive scrolling down.
pub fn wheel(delta: &MouseScrollDelta, scale: f32, step: f32) -> Point {
    match delta {
        MouseScrollDelta::LineDelta(across, down) => Point::new(-across * step, -down * step),
        MouseScrollDelta::PixelDelta(by) => Point::new(-by.x as f32 / scale, -by.y as f32 / scale),
        _ => Point::ZERO,
    }
}

#[cfg(any(target_os = "ios", target_os = "android"))]
pub fn unmodified(event: &KeyEvent) -> WindowKey {
    event.logical_key.clone()
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub fn unmodified(event: &KeyEvent) -> WindowKey {
    event.key_without_modifiers.clone()
}

/// A browser says only what the key made. Where that isn't a plain letter or digit, as with Option on a Mac, the key's
/// place says which it is.
#[cfg(target_arch = "wasm32")]
pub fn unmodified(event: &KeyEvent) -> WindowKey {
    let plain = |text: &str| text.chars().all(|letter| letter.is_ascii_alphanumeric());
    match (&event.logical_key, event.physical_key) {
        (WindowKey::Character(text), place) if !plain(text) => {
            let letter = placed(place).map(|letter| WindowKey::Character(letter.to_string().into()));
            letter.unwrap_or_else(|| event.logical_key.clone())
        }
        _ => event.logical_key.clone(),
    }
}

/// The letter or digit a key has on a US keyboard.
pub fn placed(key: PhysicalKey) -> Option<char> {
    let PhysicalKey::Code(code) = key else { return None };
    let name = format!("{code:?}");
    let letter = name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit"))?;
    letter.chars().next().map(|letter| letter.to_ascii_lowercase())
}

/// winit's names for keys are those of browsers, but for these.
fn place_of(key: PhysicalKey) -> String {
    match key {
        PhysicalKey::Code(KeyCode::MetaLeft) => "MetaLeft".to_owned(),
        PhysicalKey::Code(KeyCode::MetaRight) => "MetaRight".to_owned(),
        PhysicalKey::Code(code) => format!("{code:?}"),
        PhysicalKey::Unidentified(_) => String::new(),
    }
}

fn raw_key(event: &KeyEvent) -> RawKey {
    let key = unmodified(event);
    match &key {
        WindowKey::Named(NamedKey::Insert) => RawKey::Insert,
        WindowKey::Named(NamedKey::Shift) => RawKey::Shift,
        WindowKey::Named(NamedKey::Control) => RawKey::Control,
        WindowKey::Named(NamedKey::Alt) => RawKey::Alt,
        WindowKey::Named(NamedKey::Meta) => RawKey::Meta,
        WindowKey::Character(typed) if typed == " " => RawKey::Known(Key::Space),
        WindowKey::Character(typed) => {
            let letter = typed.chars().flat_map(char::to_lowercase).next();
            letter.map_or(RawKey::Other, |letter| RawKey::Known(Key::Character(letter)))
        }
        _ => named_key(&key).map_or(RawKey::Other, RawKey::Known),
    }
}

pub fn cursor_icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::ResizeColumn => CursorIcon::ColResize,
        Cursor::ResizeRow => CursorIcon::RowResize,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Move => CursorIcon::Move,
        Cursor::ResizeHorizontal => CursorIcon::EwResize,
        Cursor::ResizeVertical => CursorIcon::NsResize,
        Cursor::ResizeRising => CursorIcon::NeswResize,
        Cursor::ResizeFalling => CursorIcon::NwseResize,
        Cursor::ZoomIn => CursorIcon::ZoomIn,
        Cursor::ZoomOut => CursorIcon::ZoomOut,
        Cursor::Wait => CursorIcon::Wait,
        Cursor::Help => CursorIcon::Help,
        _ => CursorIcon::Default,
    }
}

/// What moved or pressed. A pen moves the same pointer as a mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    Mouse(MouseButton),
    Pen { pressure: Option<f32>, button: MouseButton },
    Finger { finger: u64, pressure: Option<f32> },
}

fn pressed(force: Option<&Force>) -> Option<f32> {
    force.map(|force| force.normalized(None) as f32)
}

pub fn moved_by(source: &PointerSource) -> By {
    match source {
        PointerSource::Touch { finger_id, force } => {
            By::Finger { finger: finger_id.into_raw() as u64, pressure: pressed(force.as_ref()) }
        }
        PointerSource::TabletTool { data, .. } => {
            By::Pen { pressure: pressed(data.force.as_ref()), button: MouseButton::Left }
        }
        _ => By::Mouse(MouseButton::Left),
    }
}

pub fn pressed_by(source: &ButtonSource) -> By {
    let button = source.clone().mouse_button().unwrap_or(MouseButton::Left);
    match source {
        ButtonSource::Touch { finger_id, force } => {
            By::Finger { finger: finger_id.into_raw() as u64, pressure: pressed(force.as_ref()) }
        }
        ButtonSource::TabletTool { data, .. } => By::Pen { pressure: pressed(data.force.as_ref()), button },
        _ => By::Mouse(button),
    }
}

/// The finger that left, if it's one of those that are `down`: the system took it, or it would have been let go of first.
pub fn taken(kind: &WindowPointer, down: &HashSet<u64>) -> Option<u64> {
    let WindowPointer::Touch(finger) = kind else { return None };
    Some(finger.into_raw() as u64).filter(|finger| down.contains(finger))
}

pub fn raw_input(event: &WindowEvent, pointer: Point, down: &HashSet<u64>, scale: f32) -> Option<RawInput> {
    let place = |position: &PhysicalPosition<f64>| Point::new(position.x as f32 / scale, position.y as f32 / scale);
    Some(match event {
        WindowEvent::PointerMoved { position, source, .. } => match moved_by(source) {
            By::Finger { finger, .. } => RawInput::Touch { finger, phase: RawTouch::Move, position: place(position) },
            _ => RawInput::Pointer { position: place(position) },
        },
        WindowEvent::PointerButton { state, button, position, .. } => {
            let is_down = *state == ElementState::Pressed;
            let button = match pressed_by(button) {
                By::Finger { finger, .. } => {
                    let phase = if is_down { RawTouch::Down } else { RawTouch::Up };
                    return Some(RawInput::Touch { finger, phase, position: place(position) });
                }
                By::Mouse(button) | By::Pen { button, .. } => button,
            };
            let button = match button {
                MouseButton::Left => RawButton::Left,
                MouseButton::Right => RawButton::Right,
                MouseButton::Middle => RawButton::Middle,
                MouseButton::Back => RawButton::Back,
                MouseButton::Forward => RawButton::Forward,
                _ => return None,
            };
            RawInput::Button { button, down: is_down, position: place(position) }
        }
        WindowEvent::PointerLeft { kind, position, .. } => RawInput::Touch {
            finger: taken(kind, down)?,
            phase: RawTouch::Cancel,
            position: position.as_ref().map_or(pointer, place),
        },
        WindowEvent::MouseWheel { delta, .. } => {
            RawInput::Wheel { delta: wheel(delta, scale, LINE_PIXELS), position: pointer }
        }
        WindowEvent::KeyboardInput { event, .. } => {
            let text = event.text.as_ref().filter(|text| !text.chars().any(char::is_control));
            RawInput::Key {
                key: raw_key(event),
                down: event.state == ElementState::Pressed,
                repeat: event.repeat,
                text: text.map(ToString::to_string),
                place: place_of(event.physical_key),
            }
        }
        WindowEvent::Focused(focused) => RawInput::Focus(*focused),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use winit::keyboard::{KeyCode, PhysicalKey};

    use super::place_of;

    #[test]
    fn a_place_has_the_name_browsers_have_for_it() {
        let named = [
            (KeyCode::KeyW, "KeyW"),
            (KeyCode::Digit1, "Digit1"),
            (KeyCode::Numpad1, "Numpad1"),
            (KeyCode::ArrowUp, "ArrowUp"),
            (KeyCode::ShiftLeft, "ShiftLeft"),
            (KeyCode::ControlRight, "ControlRight"),
            (KeyCode::AltLeft, "AltLeft"),
            (KeyCode::MetaLeft, "MetaLeft"),
            (KeyCode::MetaRight, "MetaRight"),
            (KeyCode::Backquote, "Backquote"),
            (KeyCode::BracketLeft, "BracketLeft"),
            (KeyCode::IntlBackslash, "IntlBackslash"),
            (KeyCode::Space, "Space"),
            (KeyCode::F12, "F12"),
        ];
        for (code, name) in named {
            assert_eq!(place_of(PhysicalKey::Code(code)), name);
        }
    }
}
