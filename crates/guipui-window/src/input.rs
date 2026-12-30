use guipui::event::{Key, PointerButton};
use guipui::geometry::Point;
use guipui::platform::Cursor;
use guipui_host::LINE_PIXELS;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::keyboard::{Key as WindowKey, KeyCode, NamedKey, PhysicalKey};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::CursorIcon;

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
        MouseButton::Other(which) => PointerButton::Other(which),
    }
}

/// winit's wheel is positive scrolling up; guipui's is positive scrolling down.
pub fn wheel(delta: &MouseScrollDelta, scale: f32, step: f32) -> Point {
    match delta {
        MouseScrollDelta::LineDelta(across, down) => Point::new(-across * step, -down * step),
        MouseScrollDelta::PixelDelta(by) => Point::new(-by.x as f32 / scale, -by.y as f32 / scale),
    }
}

#[cfg(any(target_os = "ios", target_os = "android"))]
pub fn unmodified(event: &KeyEvent) -> WindowKey {
    event.logical_key.clone()
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub fn unmodified(event: &KeyEvent) -> WindowKey {
    event.key_without_modifiers()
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
        PhysicalKey::Code(KeyCode::SuperLeft) => "MetaLeft".to_owned(),
        PhysicalKey::Code(KeyCode::SuperRight) => "MetaRight".to_owned(),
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
        WindowKey::Named(NamedKey::Super) => RawKey::Meta,
        WindowKey::Character(typed) => {
            let letter = typed.chars().flat_map(char::to_lowercase).next();
            letter.map_or(RawKey::Other, |letter| RawKey::Known(Key::Character(letter)))
        }
        WindowKey::Named(NamedKey::Space) => RawKey::Known(Key::Space),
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

pub fn raw_input(event: &WindowEvent, position: Point, scale: f32) -> Option<RawInput> {
    Some(match event {
        WindowEvent::CursorMoved { position, .. } => {
            RawInput::Pointer { position: Point::new(position.x as f32 / scale, position.y as f32 / scale) }
        }
        WindowEvent::MouseInput { state, button, .. } => {
            let button = match button {
                MouseButton::Left => RawButton::Left,
                MouseButton::Right => RawButton::Right,
                MouseButton::Middle => RawButton::Middle,
                MouseButton::Back => RawButton::Back,
                MouseButton::Forward => RawButton::Forward,
                MouseButton::Other(_) => return None,
            };
            RawInput::Button { button, down: *state == ElementState::Pressed, position }
        }
        WindowEvent::MouseWheel { delta, .. } => RawInput::Wheel { delta: wheel(delta, scale, LINE_PIXELS), position },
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
        WindowEvent::Touch(touch) => RawInput::Touch {
            finger: touch.id,
            phase: match touch.phase {
                TouchPhase::Started => RawTouch::Down,
                TouchPhase::Moved => RawTouch::Move,
                TouchPhase::Ended => RawTouch::Up,
                TouchPhase::Cancelled => RawTouch::Cancel,
            },
            position: Point::new(touch.location.x as f32 / scale, touch.location.y as f32 / scale),
        },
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
            (KeyCode::SuperLeft, "MetaLeft"),
            (KeyCode::SuperRight, "MetaRight"),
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
