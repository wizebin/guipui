use guipui::element::{Element, column, row, scroll, stack, text};
use guipui::event::{Event, Key, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::style::{Align, Length};
use guipui::ui::{FRICTION, STALE_PRESS_SECONDS, Ui};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Start,
    Pick(usize),
}

fn items(key: &str, count: usize) -> Element<Msg> {
    scroll().key(key).expand(1.0).children(
        (0..count).map(|index| text(format!("{key} {index}")).key(format!("{key}{index}")).on_press(Msg::Pick(index))),
    )
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

#[test]
fn clicking_a_button_sends_its_message() {
    let mut ui = ui(column().child(text("Start").key("start").on_press(Msg::Start)));
    let response = ui.click_key("start");
    assert_eq!(response.messages, vec![Msg::Start]);
    assert!(response.consumed);
}

#[test]
fn clicks_on_nothing_pass_through_to_the_scene() {
    let mut ui = ui(stack().child(text("HUD").key("hud").align_x(Align::Start).align_y(Align::Start)));
    let response = ui.click(Point::new(300.0, 200.0));
    assert!(response.messages.is_empty());
    assert!(!response.consumed);
    assert!(!ui.click_key("hud").consumed, "plain text doesn't claim the pointer");
}

#[test]
fn blocking_panels_swallow_clicks() {
    let mut ui = ui(stack().child(column().key("panel").size(200.0, 200.0).blocks_pointer(true)));
    let response = ui.click_key("panel");
    assert!(response.consumed);
    assert!(response.messages.is_empty());
}

#[test]
fn releasing_off_the_button_cancels_the_press() {
    let mut ui = ui(column().child(text("Start").key("start").on_press(Msg::Start)));
    let on = ui.point_on("start");
    ui.handle(Event::PointerDown { pointer: PointerId::MOUSE, position: on, kind: PointerKind::Mouse });
    let response = ui.handle(Event::PointerUp { pointer: PointerId::MOUSE, position: Point::new(on.x, 250.0) });
    assert!(response.messages.is_empty());
}

#[test]
fn the_wheel_scrolls_the_region_under_the_pointer() {
    let mut ui = ui(row().child(items("left", 50)).child(items("right", 50)));
    let over_right = Point::new(300.0, 100.0);
    let response = ui.scroll_by(over_right, 90.0);
    assert!(response.consumed);
    assert_eq!(ui.scroll_offset("right"), 90.0);
    assert_eq!(ui.scroll_offset("left"), 0.0);
    assert_eq!(ui.visible_texts().iter().find(|line| line.starts_with("right")).unwrap(), "right 4");
}

#[test]
fn scrolling_stops_at_the_ends() {
    let mut ui = ui(column().child(items("list", 50)));
    ui.scroll_by(Point::new(10.0, 10.0), -50.0);
    assert_eq!(ui.scroll_offset("list"), 0.0);
    ui.scroll_by(Point::new(10.0, 10.0), 100_000.0);
    assert_eq!(ui.scroll_offset("list"), 50.0 * 20.0 - 300.0);
}

#[test]
fn nested_scrolls_hand_leftover_to_the_outer_region() {
    let inner = scroll().key("inner").height(Length::Px(100.0)).children((0..10).map(|line| text(format!("{line}"))));
    let mut ui = ui(scroll().key("outer").child(inner).children((0..30).map(|line| text(format!("outer {line}")))));
    ui.scroll_by(Point::new(10.0, 50.0), 150.0);
    assert_eq!(ui.scroll_offset("inner"), 100.0);
    assert_eq!(ui.scroll_offset("outer"), 50.0);
}

#[test]
fn dragging_moves_content_with_the_finger_and_never_presses() {
    let mut ui = ui(column().child(items("list", 50)));
    let start = ui.point_on("list5");
    let response = ui.drag(start, Point::new(start.x, start.y - 80.0), 8);
    assert!(response.messages.is_empty());
    assert!(ui.scroll_offset("list") >= 80.0, "content follows the finger");
}

#[test]
fn a_still_finger_lifts_without_momentum() {
    let mut ui = ui(column().child(items("list", 100)));
    let start = Point::new(50.0, 250.0);
    let pointer = PointerId(7);
    ui.handle(Event::PointerDown { pointer, position: start, kind: PointerKind::Touch });
    ui.handle(Event::PointerMove { pointer, position: Point::new(50.0, 150.0), kind: PointerKind::Touch });
    ui.tick(1.0 / 60.0);
    ui.run(0.5);
    ui.handle(Event::PointerUp { pointer, position: Point::new(50.0, 150.0) });
    let lifted = ui.scroll_offset("list");
    ui.run(1.0);
    assert_eq!(ui.scroll_offset("list"), lifted);
}

#[test]
fn a_flick_keeps_scrolling_after_release() {
    let mut ui = ui(column().child(items("list", 200)));
    ui.drag(Point::new(50.0, 250.0), Point::new(50.0, 150.0), 4);
    let released = ui.scroll_offset("list");
    ui.run(2.0);
    assert!(ui.scroll_offset("list") > released + 100.0);
}

#[test]
fn a_fling_coasts_and_comes_to_rest() {
    let mut ui = ui(column().child(items("list", 500)));
    let response = ui.handle(Event::Fling { position: Point::new(50.0, 50.0), velocity: Point::new(0.0, 900.0) });
    assert!(response.consumed);
    ui.run(0.25);
    let early = ui.scroll_offset("list");
    assert!(early > 100.0);
    ui.run(5.0);
    let rest = ui.scroll_offset("list");
    ui.run(1.0);
    assert_eq!(ui.scroll_offset("list"), rest, "it stops");
    let coast = 900.0 / FRICTION;
    assert!((rest - f64::from(coast)).abs() < 30.0, "coasts about v/friction: {rest} vs {coast}");
}

#[test]
fn a_touch_stops_a_fling() {
    let mut ui = ui(column().child(items("list", 500)));
    ui.handle(Event::Fling { position: Point::new(50.0, 50.0), velocity: Point::new(0.0, 900.0) });
    ui.run(0.1);
    ui.handle(Event::PointerDown { pointer: PointerId(3), position: Point::new(50.0, 50.0), kind: PointerKind::Touch });
    let held = ui.scroll_offset("list");
    ui.run(0.5);
    assert_eq!(ui.scroll_offset("list"), held);
}

#[test]
fn scroll_position_survives_a_rebuild() {
    let mut ui = ui(column().child(items("list", 50)));
    ui.scroll_by(Point::new(10.0, 10.0), 120.0);
    ui.set_root(column().child(items("list", 60)));
    assert_eq!(ui.scroll_offset("list"), 120.0);
}

#[test]
fn hidden_buttons_cant_be_clicked_through_the_clip() {
    let mut ui =
        ui(column().child(items("list", 50).expand(0.0).height(Length::Px(100.0))).child(column().expand(1.0)));
    let under = ui.rect("list6").center();
    assert!(ui.click(under).messages.is_empty());
}

#[test]
fn a_cancelled_touch_presses_nothing() {
    let mut ui = ui(column().child(text("Start").key("start").on_press(Msg::Start)));
    let position = ui.point_on("start");
    let pointer = PointerId(2);
    ui.handle(Event::PointerDown { pointer, position, kind: PointerKind::Touch });
    assert!(ui.pressed().is_some());
    let response = ui.handle(Event::PointerCancel { pointer });
    assert!(response.messages.is_empty(), "taking a touch away isn't a tap");
    assert!(ui.pressed().is_none());
    assert!(ui.handle(Event::PointerUp { pointer, position }).messages.is_empty(), "and its lifting comes to nothing");
}

#[test]
fn a_press_whose_release_was_lost_is_forgotten_when_the_next_begins() {
    let mut ui = ui(column().child(text("Start").key("start").on_press(Msg::Start)).child(items("list", 5)));
    let lost = ui.point_on("start");
    ui.handle(Event::PointerDown { pointer: PointerId(2), position: lost, kind: PointerKind::Touch });
    ui.run(STALE_PRESS_SECONDS + 1.0);
    let held = ui.pressed();
    assert!(held.is_some(), "it holds until something else is pressed");
    let position = ui.point_on("list2");
    let pointer = PointerId(3);
    ui.handle(Event::PointerDown { pointer, position, kind: PointerKind::Touch });
    assert_ne!(ui.pressed(), held, "the old press no longer holds its button down");
    assert_eq!(ui.handle(Event::PointerUp { pointer, position }).messages, vec![Msg::Pick(2)]);
    assert!(ui.pressed().is_none());
}

#[test]
fn the_key_under_a_point_is_the_nearest_one_around_what_would_take_the_press() {
    let mut ui = ui(column().child(text("Start").key("start").on_press(Msg::Start)).child(text("plain").key("plain")));
    let start = ui.point_on("start");
    assert_eq!(ui.key_at(start).as_deref(), Some("start"));
    let plain = ui.point_on("plain");
    assert_eq!(ui.key_at(plain), None, "nothing there would take a press");
}

#[test]
fn a_mouse_does_not_drag_the_page() {
    let page = scroll::<()>().key("page").children((0..20).map(|row| column().key(format!("row-{row}")).height(50)));
    let mut ui = Ui::new(Size::new(100.0, 100.0), page);
    let top = |ui: &mut Ui<()>| ui.layout().find("row-0").unwrap().rect.y;
    for (kind, moved) in [(PointerKind::Mouse, false), (PointerKind::Touch, true)] {
        let pointer = PointerId(7);
        ui.handle(Event::PointerDown { pointer, position: Point::new(50.0, 90.0), kind });
        ui.handle(Event::PointerMove { pointer, position: Point::new(50.0, 20.0), kind });
        ui.handle(Event::PointerUp { pointer, position: Point::new(50.0, 20.0) });
        assert_eq!(top(&mut ui) < 0.0, moved, "{kind:?}");
    }
}

#[test]
fn an_interface_says_whether_something_is_open_that_escape_would_close() {
    let shown = |open: bool| column().child(open.then(|| text("A menu").on_dismiss(Msg::Start)));
    let mut ui = Ui::new(Size::new(200.0, 200.0), shown(false));
    assert!(!ui.is_open());
    ui.set_root(shown(true));
    assert!(ui.is_open());
    assert_eq!(ui.press(Key::Escape).messages, [Msg::Start]);
}
