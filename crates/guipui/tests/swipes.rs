use guipui::element::{Element, column, row, scroll, text};
use guipui::event::{Event, PointerId, PointerKind, Swipe, SwipePhase, SwipeWay};
use guipui::geometry::{Edge, Point, Size};
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Swiped(Swipe),
    Pressed,
}

fn told(swipe: &Swipe) -> Msg {
    Msg::Swiped(*swipe)
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    let mut ui = Ui::new(Size::new(300.0, 300.0), root);
    ui.tick(1.0 / 60.0);
    ui
}

fn tall() -> Element<Msg> {
    column().children((0..50).map(|line| text(format!("line {line}")).height(30.0)))
}

fn drag(ui: &mut Ui<Msg>, kind: PointerKind, from: (f32, f32), to: (f32, f32), frames: usize) -> Vec<Msg> {
    let pointer = PointerId(1);
    let (from, to) = (Point::new(from.0, from.1), Point::new(to.0, to.1));
    let mut messages = ui.handle(Event::PointerDown { pointer, position: from, kind }).messages;
    for frame in 1..=frames {
        let along = frame as f32 / frames as f32;
        let position = Point::new(from.x + (to.x - from.x) * along, from.y + (to.y - from.y) * along);
        messages.extend(ui.handle(Event::PointerMove { pointer, position, kind }).messages);
        messages.extend(ui.tick(1.0 / 60.0));
    }
    messages.extend(ui.handle(Event::PointerUp { pointer, position: to }).messages);
    messages
}

fn swipes(messages: &[Msg]) -> Vec<Swipe> {
    messages.iter().filter_map(|message| if let Msg::Swiped(swipe) = message { Some(*swipe) } else { None }).collect()
}

fn phases(messages: &[Msg]) -> Vec<SwipePhase> {
    let mut phases: Vec<SwipePhase> = swipes(messages).iter().map(|swipe| swipe.phase).collect();
    phases.dedup();
    phases
}

const WHOLE: [SwipePhase; 3] = [SwipePhase::Began, SwipePhase::Moved, SwipePhase::Ended];

#[test]
fn it_says_how_far_and_how_fast_and_nothing_is_pressed() {
    let button = text("press me").size(200, 100).on_press(Msg::Pressed);
    let page = || column().fill().child(button.clone()).on_swipe(SwipeWay::Sideways, told);
    for kind in [PointerKind::Touch, PointerKind::Mouse] {
        let messages = drag(&mut ui(page()), kind, (150.0, 50.0), (50.0, 55.0), 10);
        assert_eq!(phases(&messages), WHOLE, "{kind:?}");
        assert!(!messages.contains(&Msg::Pressed));
        let last = swipes(&messages).pop().expect("it ended");
        assert_eq!(last.moved, -100.0);
        assert!((-700.0..-450.0).contains(&last.speed), "10 pixels a frame is 600 a second: {}", last.speed);
        assert!(last.heading() < -150.0);
        assert_eq!(drag(&mut ui(page()), kind, (150.0, 50.0), (152.0, 50.0), 2), [Msg::Pressed]);
    }
}

#[test]
fn a_flick_within_a_frame_still_has_speed_and_a_finger_that_waits_has_none() {
    let mut page = ui(column().fill().on_swipe(SwipeWay::Right, told));
    let (pointer, kind) = (PointerId(1), PointerKind::Touch);
    let at = |x: f32| Point::new(x, 50.0);
    for wait in [0.0, 0.5] {
        page.handle(Event::PointerDown { pointer, position: at(50.0), kind });
        page.handle(Event::PointerMove { pointer, position: at(90.0), kind });
        page.run(wait);
        let speed = swipes(&page.handle(Event::PointerUp { pointer, position: at(90.0) }).messages)[0].speed;
        assert_eq!(speed > 500.0, wait == 0.0, "{speed}");
        assert!(wait == 0.0 || speed < 1.0, "{speed}");
    }
}

#[test]
fn scrolling_and_swiping_share_a_finger() {
    let list = scroll().key("list").fill().child(tall());
    let mut page = ui(column().fill().child(list).on_swipe(SwipeWay::Sideways, told).on_swipe(SwipeWay::Down, told));
    let touch = PointerKind::Touch;
    assert!(drag(&mut page, touch, (100.0, 250.0), (105.0, 150.0), 10).is_empty());
    let scrolled = page.scroll_offset("list");
    assert!(scrolled >= 100.0);
    assert_eq!(phases(&drag(&mut page, touch, (200.0, 100.0), (100.0, 110.0), 10)), WHOLE);
    page.run(3.0);
    let rested = page.scroll_offset("list");
    assert!(drag(&mut page, touch, (100.0, 100.0), (100.0, 140.0), 10).is_empty(), "there's still some way to go up");
    assert!(page.scroll_offset("list") < rested);
    drag(&mut page, touch, (100.0, 10.0), (100.0, 290.0), 3);
    page.run(3.0);
    assert_eq!(page.scroll_offset("list"), 0.0);
    assert_eq!(phases(&drag(&mut page, touch, (100.0, 100.0), (100.0, 200.0), 10)), WHOLE, "at the top it's a swipe");
}

#[test]
fn an_edge_only_hears_what_begins_there_and_goes_inwards() {
    let page = || ui(row().fill().child(tall()).on_edge_swipe(Edge::Left, 20.0, told));
    let swiped = |from: f32, to: f32| drag(&mut page(), PointerKind::Touch, (from, 50.0), (to, 50.0), 5);
    assert_eq!(phases(&swiped(10.0, 100.0)), WHOLE);
    assert!(swiped(40.0, 120.0).is_empty());
    assert!(swiped(15.0, 0.0).is_empty());
}

#[test]
fn one_taken_away_says_so() {
    let mut page = ui(column().fill().on_swipe(SwipeWay::Up, told));
    let (pointer, kind) = (PointerId(1), PointerKind::Touch);
    page.handle(Event::PointerDown { pointer, position: Point::new(50.0, 200.0), kind });
    page.handle(Event::PointerMove { pointer, position: Point::new(50.0, 100.0), kind });
    let messages = page.handle(Event::PointerCancel { pointer }).messages;
    assert_eq!(phases(&messages), [SwipePhase::Cancelled]);
    assert!(page.handle(Event::PointerUp { pointer, position: Point::ZERO }).messages.is_empty());
}

#[test]
fn what_is_over_the_page_keeps_its_swipes_to_itself() {
    let over = column().size(200, 200).blocks_pointer(true).float(guipui::style::Float::screen());
    let mut page = ui(column().fill().child(over).on_swipe(SwipeWay::Sideways, told));
    assert!(drag(&mut page, PointerKind::Touch, (150.0, 100.0), (50.0, 100.0), 5).is_empty());
}
