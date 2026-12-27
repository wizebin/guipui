use guipui::component::{Cx, component};
use guipui::element::{Element, column, row, scroll, text};
use guipui::event::{Event, Key, Modifiers, PointerEvent, PointerId, PointerKind, PointerPhase, ScrollEvent, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Picked(usize),
    Typed(String),
    Escaped,
    Saved,
    Paged,
    Over(&'static str, bool),
    Focused(&'static str, bool),
    Dragged(PointerPhase, i32),
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

fn menu(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let open = cx.state("open", || true);
    let label = if *open.get() { "open" } else { "closed" };
    column().child(text(label)).child(column().key("item").size(100, 40).on_press((open.set(false), Msg::Picked(3))))
}

#[test]
fn one_press_can_change_state_and_send_a_message() {
    let mut ui = ui(column().child(component(menu, ())));
    assert_eq!(ui.click_key("item").messages, [Msg::Picked(3)]);
    assert_eq!(ui.visible_texts(), ["closed"]);
}

#[test]
fn keys_and_text_reach_whatever_the_focused_element_is_inside() {
    let escape = |key| (key == Key::Escape).then_some(Msg::Escaped);
    let root = column()
        .on_key(escape)
        .on_text(|typed| Msg::Typed(typed.to_owned()))
        .child(column().key("button").size(100, 40).focusable(true));
    let mut ui = ui(root);
    ui.focus_key("button");
    assert_eq!(ui.handle(Event::Key(Key::Escape)).messages, [Msg::Escaped]);
    assert_eq!(ui.handle(Event::Text("a".to_owned())).messages, [Msg::Typed("a".to_owned())]);
    assert!(!ui.handle(Event::Key(Key::Enter)).consumed);
}

#[test]
fn shortcuts_work_whatever_has_focus() {
    let save = Shortcut::new(Key::Character('s')).control();
    let root = column()
        .shortcut(save, Msg::Saved)
        .shortcut(Key::Custom(7), Msg::Paged)
        .child(column().key("button").size(100, 40).focusable(true));
    let mut ui = ui(root);
    assert!(!ui.handle(Event::Key(Key::Character('s'))).consumed);
    ui.set_modifiers(Modifiers { control: true, ..Modifiers::NONE });
    assert_eq!(ui.handle(Event::Key(Key::Character('s'))).messages, [Msg::Saved]);
    ui.set_modifiers(Modifiers::NONE);
    assert_eq!(ui.handle(Event::Key(Key::Custom(7))).messages, [Msg::Paged]);
}

#[test]
fn the_focused_element_takes_a_key_before_a_shortcut_does() {
    let root = column().shortcut(Key::Enter, Msg::Saved).child(
        column().key("field").size(100, 40).focusable(true).on_key(|key| (key == Key::Enter).then_some(Msg::Escaped)),
    );
    let mut ui = ui(root);
    ui.focus_key("field");
    assert_eq!(ui.handle(Event::Key(Key::Enter)).messages, [Msg::Escaped]);
}

fn move_to(ui: &mut Ui<Msg>, x: f32, y: f32) -> Vec<Msg> {
    let position = Point::new(x, y);
    ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse }).messages
}

#[test]
fn elements_hear_the_pointer_come_and_go() {
    let root = column()
        .child(
            row()
                .size(200, 50)
                .on_hover(|over| Msg::Over("row", over))
                .child(column().size(50, 50).on_hover(|over| Msg::Over("cell", over))),
        )
        .child(column().size(200, 50).on_hover(|over| Msg::Over("other", over)));
    let mut ui = ui(root);
    assert_eq!(move_to(&mut ui, 10.0, 10.0), [Msg::Over("cell", true), Msg::Over("row", true)]);
    assert_eq!(move_to(&mut ui, 100.0, 10.0), [Msg::Over("cell", false)]);
    assert_eq!(move_to(&mut ui, 100.0, 60.0), [Msg::Over("row", false), Msg::Over("other", true)]);
    assert_eq!(ui.handle(Event::PointerLeave).messages, [Msg::Over("other", false)]);
}

#[test]
fn elements_hear_focus_come_and_go() {
    let root = column()
        .on_focus(|focused| Msg::Focused("group", focused))
        .child(column().key("first").size(100, 40).focusable(true).on_focus(|focused| Msg::Focused("first", focused)))
        .child(column().key("second").size(100, 40).focusable(true));
    let mut ui = ui(root);
    ui.focus_key("first");
    assert_eq!(ui.tick(0.016), [Msg::Focused("first", true), Msg::Focused("group", true)]);
    ui.focus_key("second");
    assert_eq!(ui.tick(0.016), [Msg::Focused("first", false)]);
    ui.set_focus(None);
    assert_eq!(ui.tick(0.016), [Msg::Focused("group", false)]);
}

#[test]
fn a_pressed_element_follows_the_pointer_wherever_it_goes() {
    let drag = |event: &PointerEvent| Msg::Dragged(event.phase, event.local.x as i32);
    let root = column()
        .child(column().size(300, 50))
        .child(row().child(column().size(100, 20)).child(column().key("thumb").size(20, 20).on_pointer(drag)));
    let mut ui = ui(root);
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let down = ui.handle(Event::PointerDown { pointer, position: Point::new(105.0, 60.0), kind });
    assert_eq!(down.messages, [Msg::Dragged(PointerPhase::Down, 5)]);
    let moved = ui.handle(Event::PointerMove { pointer, position: Point::new(250.0, 10.0), kind });
    assert_eq!(moved.messages, [Msg::Dragged(PointerPhase::Move, 150)]);
    let up = ui.handle(Event::PointerUp { pointer, position: Point::new(30.0, 200.0) });
    assert_eq!(up.messages, [Msg::Dragged(PointerPhase::Up, -70)]);
}

#[test]
fn an_element_hears_where_an_unpressed_pointer_is() {
    let track = |event: &PointerEvent| Msg::Dragged(event.phase, event.local.x as i32);
    let root = column().pad(10).child(column().size(100, 100).on_move(track).child(column().size(50, 50)));
    let mut ui = ui(root);
    assert_eq!(move_to(&mut ui, 5.0, 5.0), [], "outside it");
    assert_eq!(move_to(&mut ui, 30.0, 30.0), [Msg::Dragged(PointerPhase::Move, 20)], "over a child of it");
    let (pointer, position, kind) = (PointerId::MOUSE, Point::new(30.0, 30.0), PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position, kind });
    assert_eq!(move_to(&mut ui, 60.0, 30.0), [], "pressed, it's for on_pointer to follow");
}

#[test]
fn an_element_can_take_scrolling_from_the_region_it_is_in() {
    let zoom = |event: &ScrollEvent| Msg::Dragged(PointerPhase::Move, (event.delta.y + event.local.x) as i32);
    let inner = scroll().key("inner").size(40, 40).child(column().size(40, 400));
    let taker = column().size(100, 100).on_scroll(zoom).child(inner);
    let root = scroll().key("outer").size(200, 200).child(taker).child(column().size(100, 900));
    let mut ui = ui(root);
    let wheel =
        |across: f32, down: f32| Event::Scroll { position: Point::new(across, down), delta: Point::new(0.0, 30.0) };
    assert_eq!(ui.handle(wheel(80.0, 80.0)).messages, [Msg::Dragged(PointerPhase::Move, 110)]);
    assert_eq!(ui.scroll_offset("outer"), 0.0, "the region round it stays put");
    assert_eq!(ui.handle(wheel(20.0, 20.0)).messages, []);
    assert_eq!(ui.scroll_offset("inner"), 30.0, "a region inside it scrolls");
    ui.handle(wheel(80.0, 150.0));
    assert_eq!(ui.scroll_offset("outer"), 30.0, "and beside it the region scrolls as ever");
}
