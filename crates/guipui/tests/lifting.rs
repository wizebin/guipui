use guipui::element::{Element, column, row, scroll, text};
use guipui::event::{Event, ItemOver, Key, Modifiers, Pinch, PointerId, PointerKind, Response};
use guipui::geometry::{Axis, Point, Size};
use guipui::platform::Cursor;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pressed(&'static str),
    Over(&'static str, Option<(String, bool)>),
    Dropped(&'static str, String),
    Pinched(i32, Point, Point),
}

const CARDS: [&str; 3] = ["one", "two", "three"];

fn card(name: &'static str) -> Element<Msg> {
    row()
        .key(name)
        .size(100, 40)
        .drag_item(name)
        .on_press(Msg::Pressed(name))
        .on_item_over(move |over: Option<&ItemOver>| {
            Msg::Over(name, over.map(|over| (over.item.to_string(), over.along(Axis::Vertical) < 0.5)))
        })
        .on_item_drop(move |over| Msg::Dropped(name, over.item.to_string()))
        .child(text(name))
}

fn board() -> Element<Msg> {
    let from = column().key("from").size(100, 300).children(CARDS.map(card));
    let to = column().key("to").size(100, 300).on_item_drop(|over| Msg::Dropped("to", over.item.to_string()));
    row().child(from).child(to.child(card("four")))
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

fn mouse(ui: &mut Ui<Msg>, press: Option<bool>, x: f32, y: f32) -> Response<Msg> {
    let (pointer, position, kind) = (PointerId::MOUSE, Point::new(x, y), PointerKind::Mouse);
    ui.handle(match press {
        Some(true) => Event::PointerDown { pointer, position, kind },
        Some(false) => Event::PointerUp { pointer, position },
        None => Event::PointerMove { pointer, position, kind },
    })
}

fn over(name: &'static str, item: &str, before: bool) -> Msg {
    Msg::Over(name, Some((item.to_owned(), before)))
}

#[test]
fn an_item_is_dragged_to_another_list() {
    let mut ui = ui(board());
    mouse(&mut ui, Some(true), 10.0, 50.0);
    assert_eq!(mouse(&mut ui, None, 11.0, 50.0).messages, [], "a press can shake a little");
    assert_eq!(mouse(&mut ui, None, 20.0, 50.0).messages, [over("two", "two", true)]);
    assert_eq!(ui.dragged_item(), Some("two"));
    assert_eq!(ui.cursor(), Cursor::Grabbing);
    assert_eq!(mouse(&mut ui, None, 120.0, 30.0).messages, [Msg::Over("two", None), over("four", "two", false)]);
    assert_eq!(mouse(&mut ui, None, 120.0, 5.0).messages, [over("four", "two", true)]);
    let dropped = mouse(&mut ui, Some(false), 120.0, 5.0).messages;
    assert_eq!(dropped, [Msg::Over("four", None), Msg::Dropped("four", "two".into())]);
    assert_eq!(ui.dragged_item(), None);
}

#[test]
fn what_no_card_is_under_goes_to_the_list_and_nothing_outside_takes_it() {
    let mut ui = ui(board());
    assert_eq!(
        ui.drag_mouse(Point::new(10.0, 10.0), Point::new(150.0, 200.0), 2).messages.last(),
        Some(&Msg::Dropped("to", "one".into()))
    );
    let missed = ui.drag_mouse(Point::new(10.0, 10.0), Point::new(350.0, 200.0), 2).messages;
    assert!(!missed.iter().any(|message| matches!(message, Msg::Dropped(..) | Msg::Pressed(_))), "{missed:?}");
}

#[test]
fn a_press_that_does_not_move_is_still_a_press_and_escape_puts_an_item_back() {
    let mut ui = ui(board());
    assert_eq!(ui.click_key("one").messages, [Msg::Pressed("one")]);
    mouse(&mut ui, Some(true), 10.0, 10.0);
    mouse(&mut ui, None, 130.0, 10.0);
    assert_eq!(ui.press(Key::Escape).messages, [Msg::Over("four", None)]);
    assert_eq!(mouse(&mut ui, Some(false), 130.0, 10.0).messages, []);
}

#[test]
fn it_is_drawn_under_the_pointer_and_left_where_it_was() {
    let mut ui = ui(board());
    let words = |ui: &mut Ui<Msg>| {
        ui.display_list().iter().filter(|command| format!("{command:?}").contains("\"one\"")).count()
    };
    assert_eq!(words(&mut ui), 1);
    mouse(&mut ui, Some(true), 10.0, 10.0);
    mouse(&mut ui, None, 200.0, 200.0);
    assert_eq!(words(&mut ui), 2);
    ui.set_root(row());
    assert_eq!(words(&mut ui), 0, "it can go while it's held");
    mouse(&mut ui, Some(false), 200.0, 200.0);
}

fn tall() -> Element<Msg> {
    column().child(scroll().key("tall").size(100, 100).children(["a", "b", "c", "d", "e", "f"].map(card)))
}

#[test]
fn a_finger_scrolls_unless_it_rested_first() {
    let mut ui = ui(tall());
    ui.drag(Point::new(10.0, 90.0), Point::new(10.0, 20.0), 5);
    assert!(ui.scroll_offset("tall") > 50.0);
    let mut ui = self::ui(tall());
    let (pointer, kind) = (PointerId(1), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: Point::new(10.0, 50.0), kind });
    ui.run(0.8);
    ui.handle(Event::PointerMove { pointer, position: Point::new(10.0, 62.0), kind });
    assert_eq!(ui.dragged_item(), Some("b"));
    assert_eq!(ui.scroll_offset("tall"), 0.0);
}

#[test]
fn holding_an_item_at_the_end_of_a_list_scrolls_it() {
    let mut ui = ui(tall());
    mouse(&mut ui, Some(true), 10.0, 10.0);
    mouse(&mut ui, None, 10.0, 95.0);
    assert!(ui.animating());
    let told = ui.run(1.5);
    assert_eq!(ui.scroll_offset("tall"), 140.0);
    assert_eq!(told.last(), Some(&over("f", "a", false)), "what's under it has changed");
    assert!(!ui.animating(), "it's at the end");
    let dropped = mouse(&mut ui, Some(false), 10.0, 95.0).messages;
    assert_eq!(dropped.last(), Some(&Msg::Dropped("f", "a".into())));
}

fn map() -> Element<Msg> {
    let told = |pinch: &Pinch| Msg::Pinched((pinch.by * 100.0).round() as i32, pinch.position, pinch.moved);
    let map = column().key("map").size(200, 200).on_pinch(told).child(row().size(50, 50).on_press(Msg::Pressed("pin")));
    scroll().size(300, 200).child(row().height(50)).child(map).child(row().height(500))
}

#[test]
fn two_fingers_pinch_and_press_nothing() {
    let mut ui = ui(map());
    let finger = |ui: &mut Ui<Msg>, id: u64, x: f32, y: f32, down: bool| {
        let (pointer, position, kind) = (PointerId(id), Point::new(x, y), PointerKind::Touch);
        ui.handle(match down {
            true => Event::PointerDown { pointer, position, kind },
            false => Event::PointerMove { pointer, position, kind },
        })
        .messages
    };
    finger(&mut ui, 1, 10.0, 60.0, true);
    finger(&mut ui, 2, 110.0, 60.0, true);
    assert_eq!(
        finger(&mut ui, 2, 160.0, 60.0, false),
        [Msg::Pinched(150, Point::new(85.0, 10.0), Point::new(25.0, 0.0))]
    );
    let lifted =
        [1, 2].map(|id| ui.handle(Event::PointerUp { pointer: PointerId(id), position: Point::new(10.0, 60.0) }));
    assert!(lifted.iter().all(|response| response.messages.is_empty()));
}

#[test]
fn a_trackpad_and_a_wheel_with_control_pinch_too() {
    let mut ui = ui(map());
    let position = Point::new(20.0, 70.0);
    let at = Point::new(20.0, 20.0);
    assert_eq!(ui.handle(Event::Pinch { position, by: 1.1 }).messages, [Msg::Pinched(110, at, Point::ZERO)]);
    assert_eq!(ui.handle(Event::Pinch { position, by: f32::NAN }).messages, []);
    ui.handle(Event::Modifiers(Modifiers { control: true, ..Modifiers::NONE }));
    let turned = ui.handle(Event::Scroll { position, delta: Point::new(0.0, 40.0) }).messages;
    assert_eq!(turned, [Msg::Pinched(82, at, Point::ZERO)]);
    ui.handle(Event::Modifiers(Modifiers::NONE));
    assert_eq!(ui.handle(Event::Scroll { position, delta: Point::new(0.0, 40.0) }).messages, [], "it scrolls");
}
