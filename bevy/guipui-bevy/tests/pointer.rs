use bevy::app::{App, Update};
use bevy::ecs::entity::Entity;
use bevy::ecs::message::Messages;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::ResMut;
use bevy::input::ButtonState;
use bevy::input::mouse::{MouseButton, MouseButtonInput};
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::math::Vec2;
use bevy::time::Time;
use bevy::window::{CursorLeft, CursorMoved, WindowEvent};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::Point;
use guipui_bevy::input::PointerInput;

#[derive(Resource, Default)]
struct Heard {
    events: Vec<Event>,
    ignored: Vec<String>,
}

fn listen(mut pointer: PointerInput, mut heard: ResMut<Heard>) {
    let events = pointer.events();
    heard.events.extend(events);
    let ignored = pointer.ignored();
    heard.ignored.extend(ignored);
}

fn app() -> App {
    let mut app = App::new();
    app.init_resource::<Time>().init_resource::<Heard>().add_message::<WindowEvent>().add_systems(Update, listen);
    app
}

fn frame(app: &mut App, events: Vec<WindowEvent>) -> (Vec<Event>, Vec<String>) {
    let mut messages = app.world_mut().resource_mut::<Messages<WindowEvent>>();
    for event in events {
        messages.write(event);
    }
    app.update();
    let mut heard = app.world_mut().resource_mut::<Heard>();
    (std::mem::take(&mut heard.events), std::mem::take(&mut heard.ignored))
}

fn moved(x: f32, y: f32) -> WindowEvent {
    WindowEvent::CursorMoved(CursorMoved { window: Entity::PLACEHOLDER, position: Vec2::new(x, y), delta: None })
}

fn button(state: ButtonState) -> WindowEvent {
    WindowEvent::MouseButtonInput(MouseButtonInput { button: MouseButton::Left, state, window: Entity::PLACEHOLDER })
}

fn touch(phase: TouchPhase, id: u64, x: f32, y: f32) -> WindowEvent {
    let position = Vec2::new(x, y);
    WindowEvent::TouchInput(TouchInput { phase, position, window: Entity::PLACEHOLDER, force: None, id })
}

#[test]
fn a_click_after_the_cursor_left_still_lands() {
    let mut app = app();
    let at = Point::new(152.0, 315.0);
    frame(&mut app, vec![moved(at.x, at.y), button(ButtonState::Pressed), button(ButtonState::Released)]);
    let left = WindowEvent::CursorLeft(CursorLeft { window: Entity::PLACEHOLDER });
    let (events, ignored) = frame(&mut app, vec![left, button(ButtonState::Pressed), button(ButtonState::Released)]);
    let pointer = PointerId::MOUSE;
    assert_eq!(
        events,
        vec![
            Event::PointerLeave,
            Event::PointerDown { pointer, position: at, kind: PointerKind::Mouse },
            Event::PointerUp { pointer, position: at },
        ]
    );
    assert!(ignored.is_empty());
}

#[test]
fn presses_left_out_are_told_with_why() {
    let mut app = app();
    let (events, ignored) = frame(&mut app, vec![button(ButtonState::Pressed)]);
    assert!(events.is_empty());
    assert_eq!(ignored.len(), 1, "a press before the cursor has been anywhere: {ignored:?}");
    let started = touch(TouchPhase::Started, 0, 40.0, 40.0);
    let (events, ignored) = frame(&mut app, vec![started, moved(40.0, 40.0), button(ButtonState::Pressed)]);
    assert_eq!(events.len(), 1, "only the touch itself: {events:?}");
    assert_eq!(ignored.len(), 1, "the mouse press that stands in for it: {ignored:?}");
}

#[test]
fn a_cancelled_touch_is_taken_away_rather_than_lifted() {
    let mut app = app();
    let events = vec![touch(TouchPhase::Started, 4, 10.0, 10.0), touch(TouchPhase::Canceled, 4, 10.0, 10.0)];
    let (events, _) = frame(&mut app, events);
    assert_eq!(events.last(), Some(&Event::PointerCancel { pointer: PointerId(5) }));
}
