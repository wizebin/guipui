//! Bevy's input, as events for an interface.

use bevy::ecs::message::MessageReader;
use bevy::ecs::system::SystemParam;
use bevy::ecs::system::{Local, Res};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key as KeyboardKey, KeyCode};
use bevy::input::mouse::{MouseButton, MouseScrollUnit};
use bevy::input::touch::TouchPhase;
use bevy::time::Time;
use bevy::window::{CursorIcon, Ime, SystemCursorIcon, WindowEvent};
use guipui::event::{Event, Key, KeyChange, Modifiers, PointerButton, PointerId, PointerKind};
use guipui::geometry::Point;
use guipui::platform::Cursor;

pub const LINE_PIXELS: f32 = 40.0;
pub const EMULATED_MOUSE_SECONDS: f64 = 0.5;

#[derive(SystemParam)]
pub struct PointerInput<'w, 's> {
    window_events: MessageReader<'w, 's, WindowEvent>,
    time: Res<'w, Time>,
    last_cursor: Local<'s, Option<Point>>,
    last_touch: Local<'s, Option<f64>>,
    modifiers: Local<'s, Modifiers>,
    ignored: Local<'s, Vec<String>>,
}

pub fn cursor_icon(cursor: Cursor) -> CursorIcon {
    CursorIcon::System(match cursor {
        Cursor::Pointer => SystemCursorIcon::Pointer,
        Cursor::Text => SystemCursorIcon::Text,
        Cursor::Grab => SystemCursorIcon::Grab,
        Cursor::Grabbing => SystemCursorIcon::Grabbing,
        Cursor::ResizeColumn => SystemCursorIcon::ColResize,
        Cursor::ResizeRow => SystemCursorIcon::RowResize,
        Cursor::NotAllowed => SystemCursorIcon::NotAllowed,
        Cursor::Crosshair => SystemCursorIcon::Crosshair,
        Cursor::Move => SystemCursorIcon::Move,
        Cursor::ResizeHorizontal => SystemCursorIcon::EwResize,
        Cursor::ResizeVertical => SystemCursorIcon::NsResize,
        Cursor::ResizeRising => SystemCursorIcon::NeswResize,
        Cursor::ResizeFalling => SystemCursorIcon::NwseResize,
        Cursor::ZoomIn => SystemCursorIcon::ZoomIn,
        Cursor::ZoomOut => SystemCursorIcon::ZoomOut,
        Cursor::Wait => SystemCursorIcon::Wait,
        Cursor::Help => SystemCursorIcon::Help,
        _ => SystemCursorIcon::Default,
    })
}

fn point(position: bevy::math::Vec2) -> Point {
    Point::new(position.x, position.y)
}

fn named_key(key: &KeyboardKey) -> Option<Key> {
    match key {
        KeyboardKey::Backspace => Some(Key::Backspace),
        KeyboardKey::Delete => Some(Key::Delete),
        KeyboardKey::Enter => Some(Key::Enter),
        KeyboardKey::Tab => Some(Key::Tab),
        KeyboardKey::Escape => Some(Key::Escape),
        KeyboardKey::ArrowLeft => Some(Key::Left),
        KeyboardKey::ArrowRight => Some(Key::Right),
        KeyboardKey::ArrowUp => Some(Key::Up),
        KeyboardKey::ArrowDown => Some(Key::Down),
        KeyboardKey::Home => Some(Key::Home),
        KeyboardKey::End => Some(Key::End),
        KeyboardKey::PageUp => Some(Key::PageUp),
        KeyboardKey::PageDown => Some(Key::PageDown),
        KeyboardKey::F1 => Some(Key::Function(1)),
        KeyboardKey::F2 => Some(Key::Function(2)),
        KeyboardKey::F3 => Some(Key::Function(3)),
        KeyboardKey::F4 => Some(Key::Function(4)),
        KeyboardKey::F5 => Some(Key::Function(5)),
        KeyboardKey::F6 => Some(Key::Function(6)),
        KeyboardKey::F7 => Some(Key::Function(7)),
        KeyboardKey::F8 => Some(Key::Function(8)),
        KeyboardKey::F9 => Some(Key::Function(9)),
        KeyboardKey::F10 => Some(Key::Function(10)),
        KeyboardKey::F11 => Some(Key::Function(11)),
        KeyboardKey::F12 => Some(Key::Function(12)),
        KeyboardKey::F13 => Some(Key::Function(13)),
        KeyboardKey::F14 => Some(Key::Function(14)),
        KeyboardKey::F15 => Some(Key::Function(15)),
        KeyboardKey::F16 => Some(Key::Function(16)),
        KeyboardKey::F17 => Some(Key::Function(17)),
        KeyboardKey::F18 => Some(Key::Function(18)),
        KeyboardKey::F19 => Some(Key::Function(19)),
        KeyboardKey::F20 => Some(Key::Function(20)),
        KeyboardKey::F21 => Some(Key::Function(21)),
        KeyboardKey::F22 => Some(Key::Function(22)),
        KeyboardKey::F23 => Some(Key::Function(23)),
        KeyboardKey::F24 => Some(Key::Function(24)),
        _ => None,
    }
}

/// The letter or digit a key has on a US keyboard.
fn placed(code: KeyCode) -> Option<char> {
    let name = format!("{code:?}");
    let letter = name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit"))?;
    letter.chars().next().map(|letter| letter.to_ascii_lowercase())
}

fn held_key(key: &KeyboardKey, code: KeyCode) -> Option<Key> {
    let letter = || match key {
        KeyboardKey::Character(typed) => typed.chars().flat_map(char::to_lowercase).next().map(Key::Character),
        KeyboardKey::Space => Some(Key::Space),
        _ => None,
    };
    named_key(key).or_else(|| placed(code).map(Key::Character)).or_else(letter)
}

fn other_button(button: MouseButton) -> PointerButton {
    match button {
        MouseButton::Left => PointerButton::Main,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Back => PointerButton::Back,
        MouseButton::Forward => PointerButton::Forward,
        MouseButton::Other(which) => PointerButton::Other(which),
    }
}

fn modified(held: Modifiers, key: &KeyboardKey, down: bool) -> Option<Modifiers> {
    match key {
        KeyboardKey::Shift => Some(Modifiers { shift: down, ..held }),
        KeyboardKey::Control => Some(Modifiers { control: down, ..held }),
        KeyboardKey::Alt => Some(Modifiers { alt: down, ..held }),
        KeyboardKey::Super | KeyboardKey::Meta => Some(Modifiers { meta: down, ..held }),
        _ => None,
    }
}

impl PointerInput<'_, '_> {
    pub fn events(&mut self) -> Vec<Event> {
        let now = self.time.elapsed_secs_f64();
        let window_events: Vec<WindowEvent> = self.window_events.read().cloned().collect();
        if window_events.iter().any(|event| matches!(event, WindowEvent::TouchInput(_))) {
            *self.last_touch = Some(now);
        }
        // Some systems follow a touch with mouse events for it, which would press twice.
        let emulated = self.last_touch.is_some_and(|touched| now - touched < EMULATED_MOUSE_SECONDS);
        let mut events = Vec::new();
        for window_event in window_events {
            match window_event {
                WindowEvent::TouchInput(touch) => {
                    let pointer = PointerId(touch.id + 1);
                    let position = point(touch.position);
                    events.push(match touch.phase {
                        TouchPhase::Started => Event::PointerDown { pointer, position, kind: PointerKind::Touch },
                        TouchPhase::Moved => Event::PointerMove { pointer, position, kind: PointerKind::Touch },
                        TouchPhase::Ended => Event::PointerUp { pointer, position },
                        TouchPhase::Canceled => Event::PointerCancel { pointer },
                    });
                }
                WindowEvent::CursorMoved(moved) if !emulated => {
                    let position = point(moved.position);
                    *self.last_cursor = Some(position);
                    events.push(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
                }
                // The position is kept: a touchscreen standing in for the mouse can press with no move first.
                WindowEvent::CursorLeft(_) => events.push(Event::PointerLeave),
                WindowEvent::MouseButtonInput(button) if button.button == MouseButton::Left => {
                    if emulated {
                        self.ignored.push(format!("mouse {:?}, as it follows a touch", button.state));
                        continue;
                    }
                    let Some(position) = *self.last_cursor else {
                        self.ignored.push(format!("mouse {:?}, as the cursor hasn't been anywhere yet", button.state));
                        continue;
                    };
                    events.push(match button.state {
                        ButtonState::Pressed => {
                            Event::PointerDown { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse }
                        }
                        ButtonState::Released => Event::PointerUp { pointer: PointerId::MOUSE, position },
                    });
                }
                WindowEvent::MouseButtonInput(input) if !emulated => {
                    let Some(position) = *self.last_cursor else { continue };
                    let down = input.state == ButtonState::Pressed;
                    let button = other_button(input.button);
                    events.push(Event::Button { button, down, position, kind: PointerKind::Mouse });
                    if down && button == PointerButton::Secondary {
                        events.push(Event::Secondary { position });
                    }
                }
                WindowEvent::MouseWheel(wheel) => {
                    let Some(position) = *self.last_cursor else { continue };
                    let lines = match wheel.unit {
                        MouseScrollUnit::Line => LINE_PIXELS,
                        MouseScrollUnit::Pixel => 1.0,
                    };
                    events.push(Event::Scroll { position, delta: Point::new(-wheel.x * lines, -wheel.y * lines) });
                }
                WindowEvent::Ime(Ime::Preedit { value, .. }) => events.push(Event::Compose(value)),
                WindowEvent::Ime(Ime::Commit { value, .. }) => {
                    events.push(Event::Compose(String::new()));
                    events.push(Event::Text(value));
                }
                WindowEvent::KeyboardInput(key) => {
                    let down = key.state == ButtonState::Pressed;
                    if let Some(held) = modified(*self.modifiers, &key.logical_key, down) {
                        if held != *self.modifiers {
                            *self.modifiers = held;
                            events.push(Event::Modifiers(held));
                        }
                        continue;
                    }
                    if !key.repeat
                        && let Some(held) = held_key(&key.logical_key, key.key_code)
                    {
                        events.push(Event::KeyChange(KeyChange { key: held, down }));
                    }
                    if !down {
                        continue;
                    }
                    // With Control or Command held, a letter is a shortcut.
                    let chord = self.modifiers.control || self.modifiers.meta;
                    if let Some(named) = named_key(&key.logical_key) {
                        events.push(Event::Key(named));
                    } else if key.logical_key == KeyboardKey::ContextMenu {
                        events.push(Event::Menu);
                    } else if chord && key.logical_key == KeyboardKey::Space {
                        events.push(Event::Key(Key::Space));
                    } else if chord && let KeyboardKey::Character(typed) = &key.logical_key {
                        let letter = typed.chars().flat_map(char::to_lowercase).next();
                        // On a Russian or Greek keyboard, say, the key marked with C is still the one that copies.
                        let letter = letter.filter(char::is_ascii).or_else(|| placed(key.key_code)).or(letter);
                        events.extend(letter.map(|letter| Event::Key(Key::Character(letter))));
                    } else if let Some(text) = &key.text
                        && !text.chars().any(char::is_control)
                    {
                        events.push(Event::Text(text.to_string()));
                    }
                }
                WindowEvent::KeyboardFocusLost(_) => events.push(Event::LetGo),
                _ => {}
            }
        }
        events
    }

    pub fn ignored(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.ignored)
    }
}
