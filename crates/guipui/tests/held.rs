use std::time::Duration;

use guipui::element::{Element, column, input, text};
use guipui::event::{Event, Key, KeyChange, PointerButton, PointerId, PointerKind, PointerPhase, Response};
use guipui::file::File;
use guipui::geometry::{Point, Size};
use guipui::platform::Preferences;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pressed,
    Twice,
    Moved(PointerPhase, f32),
    Clicks(PointerPhase, u32),
    Pressure(f32),
    Menu,
    Held(Key, bool),
}

const ROOM: Size = Size { width: 200.0, height: 100.0 };

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(ROOM, root)
}

fn all(ui: &mut Ui<Msg>, events: impl IntoIterator<Item = Event>) -> Response<Msg> {
    let mut response = Response::ignored();
    for event in events {
        response.merge(ui.handle(event));
    }
    response
}

fn button(button: PointerButton, down: bool, x: f32) -> Event {
    Event::Button { button, down, position: Point::new(x, 10.0), kind: PointerKind::Mouse }
}

fn moved(x: f32) -> Event {
    Event::PointerMove { pointer: PointerId::MOUSE, position: Point::new(x, 10.0), kind: PointerKind::Mouse }
}

fn pressed(x: f32) -> Event {
    Event::PointerDown { pointer: PointerId::MOUSE, position: Point::new(x, 10.0), kind: PointerKind::Mouse }
}

fn lifted(x: f32) -> Event {
    Event::PointerUp { pointer: PointerId::MOUSE, position: Point::new(x, 10.0) }
}

#[test]
fn another_button_is_followed_until_it_is_let_go() {
    let pad = column().size(100, 50).on_button(PointerButton::Middle, |event| Msg::Moved(event.phase, event.local.x));
    let mut ui = ui(column().child(pad));
    let middle = PointerButton::Middle;
    let events = [button(middle, true, 10.0), moved(150.0), button(middle, false, 160.0), moved(20.0)];
    let told = [
        Msg::Moved(PointerPhase::Down, 10.0),
        Msg::Moved(PointerPhase::Move, 150.0),
        Msg::Moved(PointerPhase::Up, 160.0),
    ];
    assert_eq!(all(&mut ui, events).messages, told);
    assert!(!ui.handle(button(PointerButton::Back, true, 10.0)).consumed);
    ui.handle(button(middle, true, 10.0));
    assert_eq!(ui.handle(Event::LetGo).messages, [Msg::Moved(PointerPhase::Up, 10.0)]);
}

#[test]
fn a_menu_opens_unless_the_secondary_button_is_taken() {
    let secondary = PointerButton::Secondary;
    let right = |x: f32| {
        [button(secondary, true, x), Event::Secondary { position: Point::new(x, 10.0) }, button(secondary, false, x)]
    };
    let taking = column().size(50, 50).on_button(secondary, |event| Msg::Clicks(event.phase, event.clicks));
    let mut ui = ui(column().size(200, 100).on_context(|_| Msg::Menu).child(taking));
    let taken = [Msg::Clicks(PointerPhase::Down, 1), Msg::Clicks(PointerPhase::Up, 1)];
    assert_eq!(all(&mut ui, right(10.0)).messages, taken);
    assert_eq!(all(&mut ui, right(100.0)).messages, [Msg::Menu]);
}

#[test]
fn the_second_press_of_two_is_a_double_one() {
    let mut ui = ui(column().child(column().size(100, 50).on_press(Msg::Pressed).on_double_press(Msg::Twice)));
    let mut press = |after: f32, x: f32| {
        ui.tick(after);
        all(&mut ui, [pressed(x), lifted(x)]).messages
    };
    assert_eq!(press(0.1, 10.0), [Msg::Pressed]);
    assert_eq!(press(0.1, 11.0), [Msg::Pressed, Msg::Twice]);
    assert_eq!(press(0.1, 11.0), [Msg::Pressed]);
    assert_eq!(press(0.1, 11.0), [Msg::Pressed, Msg::Twice]);
    assert_eq!(press(1.0, 11.0), [Msg::Pressed]);
    assert_eq!(press(0.1, 40.0), [Msg::Pressed]);
}

#[test]
fn time_with_nothing_drawn_still_parts_two_presses() {
    let mut ui = ui(column().child(column().size(100, 50).on_double_press(Msg::Twice)));
    all(&mut ui, [pressed(10.0), lifted(10.0)]);
    ui.idle(2.0);
    ui.tick(0.1);
    assert!(all(&mut ui, [pressed(10.0), lifted(10.0)]).messages.is_empty());
    assert_eq!(all(&mut ui, [pressed(10.0), lifted(10.0)]).messages, [Msg::Twice]);
}

#[test]
fn a_pen_says_how_hard_it_presses() {
    let mut ui = ui(column().child(column().size(100, 50).on_pointer(|event| Msg::Pressure(event.pressure))));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Pen);
    let position = Point::new(10.0, 10.0);
    let hard = |pressure: f32| Event::Pressure { pointer, pressure };
    let events = [
        hard(0.25),
        Event::PointerDown { pointer, position, kind },
        hard(0.5),
        Event::PointerMove { pointer, position, kind },
        Event::PointerUp { pointer, position },
        pressed(10.0),
    ];
    let told = [0.25, 0.5, 0.5, 1.0].map(Msg::Pressure);
    assert_eq!(all(&mut ui, events).messages, told);
}

#[test]
fn keys_are_heard_going_down_and_coming_up() {
    let change = |key: Key, down: bool| Event::KeyChange(KeyChange { key, down });
    let (left, letter) = (Key::Left, Key::Character('w'));
    let field = input("").key("field");
    let game =
        column().size(50, 50).key("game").focusable(true).on_key_change(|change| Msg::Held(change.key, change.down));
    let mut ui = ui(column().child(field).child(game));
    assert_eq!(all(&mut ui, [change(letter, true), change(letter, true)]).messages, [Msg::Held(letter, true)]);
    assert!(ui.is_held(letter));
    ui.handle(change(left, true));
    assert_eq!(ui.handle(Event::LetGo).messages, [Msg::Held(letter, false), Msg::Held(left, false)]);
    assert!(!ui.is_held(left));
    assert!(ui.handle(change(left, false)).messages.is_empty());
    ui.focus_key("field");
    assert!(ui.handle(change(letter, true)).messages.is_empty());
}

#[test]
fn files_leave_with_a_drag_and_the_press_ends_there() {
    let file = || File::held("notes.txt", *b"hello");
    let chip = column().size(100, 50).on_press(Msg::Pressed).drag_files(move || vec![file()]).child(text("notes"));
    let mut ui = ui(column().child(chip));
    assert!(all(&mut ui, [pressed(10.0), moved(12.0)]).messages.is_empty());
    assert_eq!(ui.take_carried_out(), None);
    ui.handle(moved(20.0));
    assert_eq!(ui.take_carried_out(), Some(vec![file()]));
    assert!(ui.handle(lifted(20.0)).messages.is_empty());
    assert_eq!(all(&mut ui, [pressed(10.0), lifted(10.0)]).messages, [Msg::Pressed]);
    assert_eq!(ui.take_carried_out(), None);
}

#[test]
fn a_double_press_is_as_slow_as_the_system_allows() {
    let mut ui = ui(column().child(column().size(100, 50).on_double_press(Msg::Twice)));
    let mut twice = |longest: Option<Duration>| {
        ui.set_preferences(Preferences { double_click: longest, ..Preferences::default() });
        ui.tick(5.0);
        all(&mut ui, [pressed(10.0), lifted(10.0)]);
        ui.tick(0.7);
        !all(&mut ui, [pressed(10.0), lifted(10.0)]).messages.is_empty()
    };
    assert!(!twice(None));
    assert!(twice(Some(Duration::from_millis(900))));
}
