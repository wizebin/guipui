//! What's sized, moved or tilted is used where it shows, by its own measure.

use guipui::access::AccessAction;
use guipui::element::{Element, column, input, scroll, stack, text};
use guipui::event::{Direction, Event, Pinch, PointerEvent, PointerId, PointerKind, Swipe, SwipeWay};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Transform;
use guipui::paint::display::{DrawCommand, Hints, Scrollbars};
use guipui::paint::projection::Turn;
use guipui::style::Float;
use guipui::ui::Ui;

const ROOM: Size = Size { width: 400.0, height: 400.0 };

/// A quarter as large, about its middle: what's laid out from 0 to 400 shows from 150 to 250.
fn small() -> Transform {
    Transform { scale: Point::new(0.25, 0.25), ..Transform::default() }
}

fn rows<M: Clone>() -> Element<M> {
    scroll().key("list").fill().children((0..100).map(|_| column().height(50)))
}

fn finger(ui: &mut Ui<()>, from: Point, to: Point) {
    let (pointer, kind) = (PointerId(7), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: from, kind });
    for step in 1..=10 {
        let part = step as f32 / 10.0;
        let position = Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part);
        ui.handle(Event::PointerMove { pointer, position, kind });
    }
}

#[test]
fn a_finger_carries_what_it_scrolls_with_it() {
    let moved = |transform: Transform| {
        let mut ui = Ui::new(ROOM, stack().fill().child(rows().transform(transform)));
        finger(&mut ui, Point::new(200.0, 230.0), Point::new(200.0, 200.0));
        ui.scroll_offset("list")
    };
    assert!((moved(Transform::default()) - 30.0).abs() < 0.1);
    assert!((moved(small()) - 120.0).abs() < 0.1, "{}", moved(small()));
    let over = Transform { rotate: std::f32::consts::PI, ..Transform::default() };
    assert_eq!(moved(over), 0.0, "it's upside down, and at its start already");
}

#[test]
fn a_trackpad_moves_it_as_far_as_it_says_and_a_notch_by_its_lines() {
    let scrolled = |event: fn(Point) -> Event| {
        let mut ui: Ui<()> = Ui::new(ROOM, stack().fill().child(rows().transform(small())));
        ui.handle(event(Point::new(200.0, 200.0)));
        ui.scroll_offset("list")
    };
    assert!((scrolled(|position| Event::Scroll { position, delta: Point::new(0.0, 20.0) }) - 80.0).abs() < 0.1);
    assert!((scrolled(|position| Event::Notch { position, delta: Point::new(0.0, 20.0) }) - 20.0).abs() < 0.1);
}

#[test]
fn a_scrollbar_is_held_where_it_shows() {
    let mut ui: Ui<()> = Ui::new(ROOM, stack().fill().child(rows().transform(small())));
    ui.set_scrollbars(Some(Scrollbars { linger: None, ..Scrollbars::default() }));
    let right = 250.0 - 0.25 * 5.0;
    ui.drag_mouse(Point::new(right, 151.0), Point::new(right, 249.0), 10);
    let furthest = ui.scroll_of("list").unwrap().max_offset();
    assert!(ui.scroll_offset("list") > furthest * 0.95, "{} of {furthest}", ui.scroll_offset("list"));
}

#[test]
fn past_the_horizon_a_drag_keeps_the_last_place_it_had() {
    let tilted = Transform { turn: Turn::down(1.2), distance: 300.0, ..Transform::default() };
    let pad: Element<f32> = column().size(400, 400).on_pointer(|event: &PointerEvent| event.local.y).transform(tilted);
    let mut ui = Ui::new(ROOM, stack().fill().child(pad));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let mut told = ui.handle(Event::PointerDown { pointer, position: Point::new(200.0, 200.0), kind }).messages;
    for step in 1..=60 {
        for side in [-1.0, 1.0] {
            let position = Point::new(200.0, 200.0 + side * step as f32 * 40.0);
            let now = ui.handle(Event::PointerMove { pointer, position, kind }).messages;
            told.extend(now.into_iter().filter(|_| side < 0.0));
        }
    }
    let up: Vec<f32> = told.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let one_way = up.iter().all(|step| *step <= 0.0) || up.iter().all(|step| *step >= 0.0);
    assert!(told.len() > 2 && one_way, "{told:?}");
}

#[test]
fn a_swipe_is_as_long_as_what_is_swiped_over() {
    let swiped = |transform: Transform| {
        let card: Element<f32> = column().fill().on_swipe(SwipeWay::Right, |swipe: &Swipe| swipe.moved);
        let mut ui = Ui::new(ROOM, stack().fill().child(stack().fill().transform(transform).child(card)));
        let response = ui.drag(Point::new(180.0, 200.0), Point::new(220.0, 200.0), 8);
        response.messages.last().copied().unwrap_or_default()
    };
    assert!((swiped(Transform::default()) - 40.0).abs() < 0.1);
    assert!((swiped(small()) - 160.0).abs() < 0.5, "{}", swiped(small()));
}

#[test]
fn what_floats_opens_beside_where_its_element_shows() {
    let menu = column().key("menu").size(50, 20).float(Float::below());
    let held = column().size(400, 400).child(column().key("button").size(100, 40).child(menu));
    let mut ui: Ui<()> = Ui::new(ROOM, stack().fill().child(held.transform(small())));
    let menu = ui.rect_of("menu").unwrap();
    assert!((menu.x - 150.0).abs() < 1.0 && (menu.y - 160.0).abs() < 8.0, "{menu:?}");
}

#[test]
fn a_hint_is_beside_what_it_is_about() {
    let about = column().size(100, 40).on_press(()).hint("What it does");
    let mut ui: Ui<()> = Ui::new(ROOM, stack().fill().child(column().size(400, 400).transform(small()).child(about)));
    ui.set_hints(Some(Hints { delay: 0.0, ..Hints::default() }));
    ui.hover(Point::new(160.0, 155.0));
    ui.tick(0.1);
    let words = ui.display_list().into_iter().find_map(|command| match command {
        DrawCommand::Text { rect, content, .. } if &*content.text == "What it does" => Some(rect),
        _ => None,
    });
    let words = words.expect("it has been pointed at for long enough");
    assert!(words.y > 160.0 && words.y < 190.0 && words.x < 200.0, "{words:?}");
}

#[test]
fn a_keyboard_and_a_screen_reader_are_told_where_things_show() {
    let field = input("word").on_change(|_: &str| ()).key("field").size(400, 40);
    let mut ui: Ui<()> = Ui::new(ROOM, stack().fill().child(column().size(400, 400).transform(small()).child(field)));
    ui.click(Point::new(200.0, 155.0));
    let inside = |rect: Rect| rect.x >= 149.0 && rect.right() <= 251.0 && rect.y >= 149.0 && rect.bottom() <= 161.0;
    for area in [ui.typing().map(|typing| typing.area), ui.caret_area(), ui.text_input_area()] {
        assert!(inside(area.unwrap()), "{area:?}");
    }
    let told = ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some("field")).unwrap();
    assert!(inside(told.rect) && inside(told.whole), "{:?}", told.rect);
}

#[test]
fn arrows_go_by_where_things_show() {
    let button = |key: &'static str| column().key(key).size(60, 30).focusable(true).child(text(key));
    let over = |x: f32| Transform { translate: Point::new(x, 0.0), ..Transform::default() };
    // Laid out as left, middle and right, and shown with the last two the other way round.
    let all = guipui::element::row().gap(40);
    let all = all.child(button("left")).child(button("middle").transform(over(100.0)));
    let mut ui: Ui<()> = Ui::new(ROOM, all.child(button("right").transform(over(-100.0))));
    ui.focus_key("left");
    ui.nav(Direction::Right);
    assert_eq!(ui.focused_key().as_deref(), Some("right"));
}

fn tilted() -> Transform {
    Transform { turn: Turn::down(1.2), distance: 300.0, ..Transform::default() }
}

#[test]
fn a_swipe_goes_on_past_the_horizon_of_what_it_turns() {
    let page = |moved: f32| -> Element<f32> {
        let turn = Transform { turn: Turn::across(moved / 200.0 * 1.5), distance: 300.0, ..Transform::default() };
        stack().fill().child(column().fill().transform(turn).on_swipe(SwipeWay::Right, |swipe: &Swipe| swipe.moved))
    };
    let mut ui = Ui::new(ROOM, page(0.0));
    let (pointer, kind) = (PointerId(7), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: Point::new(190.0, 200.0), kind });
    let mut last = 0.0;
    for step in 1..=20 {
        let position = Point::new(190.0 + step as f32 * 10.0, 200.0);
        for moved in ui.handle(Event::PointerMove { pointer, position, kind }).messages {
            last = moved;
            ui.set_root(page(moved));
        }
    }
    assert!((last - 200.0).abs() < 0.1, "{last}");
}

#[test]
fn a_list_and_a_drag_go_on_past_the_horizon_of_what_was_pressed() {
    let card = column().size(400, 400).on_press(()).transform(tilted());
    let list = scroll().key("list").fill().child(column().height(1000)).child(card).child(column().height(3000));
    let mut ui = Ui::new(ROOM, list);
    ui.scroll_to("list", 1000.0);
    let (pointer, kind) = (PointerId(7), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: Point::new(200.0, 200.0), kind });
    for y in [330.0, 380.0] {
        ui.handle(Event::PointerMove { pointer, position: Point::new(200.0, y), kind });
    }
    assert!((ui.scroll_offset("list") - 820.0).abs() < 0.1, "{}", ui.scroll_offset("list"));

    let item: Element<()> = column().size(400, 400).transform(tilted()).drag_item("thing");
    let mut ui = Ui::new(ROOM, stack().fill().child(item));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position: Point::new(200.0, 230.0), kind });
    ui.handle(Event::PointerMove { pointer, position: Point::new(200.0, 330.0), kind });
    assert!(ui.dragged_item().is_some());
}

#[test]
fn texts_of_other_sizes_are_selected_by_how_near_they_show() {
    let small = column().size(400, 40).transform(small()).child(text("aaaa aaaa").selectable());
    let group = column().width(400).selection_group().gap(20).child(small).child(text("bbbb bbbb").selectable());
    let mut ui: Ui<()> = Ui::new(ROOM, stack().fill().child(group));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position: Point::new(390.0, 75.0), kind });
    ui.handle(Event::PointerMove { pointer, position: Point::new(390.0, 30.0), kind });
    // Under the line of the small one is after its last word.
    assert_eq!(ui.selection().as_deref(), Some("\nbbbb bbbb"));
}

#[test]
fn a_field_tells_where_its_words_show() {
    let field = input("word").on_change(|_: &str| ()).key("field").size(400, 40);
    let mut ui: Ui<()> = Ui::new(ROOM, stack().fill().child(column().size(400, 400).transform(small()).child(field)));
    let told = ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some("field")).unwrap();
    let shown = ui.text_layout(told.id).unwrap().shown;
    assert!(shown.x >= told.rect.x && shown.right() <= told.rect.right() + 0.1, "{shown:?} in {:?}", told.rect);
    assert!(shown.y >= told.rect.y && shown.y < told.rect.bottom(), "{shown:?} in {:?}", told.rect);
}

#[test]
fn a_menu_without_a_pointer_opens_where_its_element_shows() {
    let button = column().key("button").size(100, 40).focusable(true).on_context(|at: Point| at);
    let page = stack().fill().child(column().size(400, 400).transform(small()).child(button));
    let mut ui = Ui::new(ROOM, page);
    ui.focus_key("button");
    let id = ui.focused().unwrap();
    let told = [ui.handle(Event::Menu), ui.perform(id, &AccessAction::OpenMenu).unwrap()];
    assert!(told.iter().all(|told| told.messages == [Point::new(162.5, 155.0)]), "{told:?}");
}

#[test]
fn a_pinch_moves_as_far_as_its_middle_does() {
    let hears: Element<(Point, Point)> =
        column().fill().transform(small()).on_pinch(|pinch: &Pinch| (pinch.position, pinch.moved));
    let mut ui = Ui::new(ROOM, stack().fill().child(hears));
    let kind = PointerKind::Touch;
    ui.handle(Event::PointerDown { pointer: PointerId(1), position: Point::new(180.0, 200.0), kind });
    ui.handle(Event::PointerDown { pointer: PointerId(2), position: Point::new(220.0, 200.0), kind });
    let mut go = |id, x| {
        let position = Point::new(x, 200.0);
        ui.handle(Event::PointerMove { pointer: PointerId(id), position, kind }).messages.remove(0)
    };
    let (first, second) = (go(1, 190.0), go(2, 230.0));
    assert!((second.0 - first.0 - second.1).length() < 0.01 && (second.1.x - 20.0).abs() < 0.01, "{second:?}");
}

#[test]
fn what_is_inspected_is_outlined_where_it_shows() {
    let inside = column().size(400, 40).on_press(());
    let page = stack().fill().child(column().size(400, 400).transform(small()).child(inside));
    let mut ui = Ui::new(ROOM, page);
    ui.set_inspect(true);
    ui.hover(Point::new(200.0, 155.0));
    let outlined = ui.display_list().into_iter().find_map(|command| match command {
        DrawCommand::Rect { rect, border: Some(_), .. } => Some(rect),
        _ => None,
    });
    assert_eq!(outlined, Some(Rect::new(150.0, 150.0, 100.0, 10.0)));
}
