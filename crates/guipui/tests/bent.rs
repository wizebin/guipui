//! A part of the page that's on something round.

#[path = "bent/pipe.rs"]
mod pipe;

use std::sync::Arc;

use guipui::access::Refusal;
use guipui::element::{Element, column, panel, picture, scroll, stack};
use guipui::event::{Event, PointerEvent, PointerId, PointerKind, Response, Swipe, SwipeWay};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::display::DrawCommand;
use guipui::paint::panel::Panel;
use guipui::paint::picture::{Picture, Shows, WHOLE};
use guipui::paint::projection::Projection;
use guipui::ui::Ui;

use pipe::Pipe;

const ROOM: Size = Size { width: 400.0, height: 400.0 };
const BACK: f32 = 0.5;
const FRONT: f32 = 0.0;

/// A pipe as large as the window, with a panel round it that's 800 wide and 400 tall.
fn page<M: Clone + 'static>(turn: f32, within: Element<M>) -> (Ui<M>, Picture, Panel) {
    let (screen, world) = (Panel::new(800, 400), Picture::new(()));
    turned(&world, &screen, turn);
    let ui = Ui::new(ROOM, stack().fill().child(picture(&world).fill()).child(panel(&screen).child(within)));
    (ui, world, screen)
}

fn turned(world: &Picture, screen: &Panel, turn: f32) {
    world.set_shows([Shows::bent(&Picture::from(screen), Arc::new(Pipe(turn)))]);
}

fn mouse<M: Clone + 'static>(ui: &mut Ui<M>, press: Option<bool>, x: f32, y: f32) -> Response<M> {
    let (pointer, position, kind) = (PointerId::MOUSE, Point::new(x, y), PointerKind::Mouse);
    ui.handle(match press {
        Some(true) => Event::PointerDown { pointer, position, kind },
        Some(false) => Event::PointerUp { pointer, position },
        None => Event::PointerMove { pointer, position, kind },
    })
}

fn at<M: Clone + 'static>(left: f32, width: u32) -> Element<M> {
    column().absolute().margin(Insets { left, ..Insets::ZERO }).size(width, 400)
}

#[test]
fn what_is_round_the_front_is_pressed_and_what_is_round_the_back_is_not() {
    let front = at(350.0, 100).key("front").on_press("front");
    let back = at(0.0, 100).key("back").on_press("back");
    let (mut ui, world, screen) = page(BACK, column().fill().child(front).child(back));
    assert_eq!(ui.click(Point::new(200.0, 200.0)).messages, ["front"]);
    assert_eq!(ui.click_key("front").messages, ["front"]);
    let id = |ui: &mut Ui<&'static str>, key: &str| ui.find(key).unwrap().id;
    let hidden = id(&mut ui, "back");
    assert_eq!(ui.aim(hidden, None).unwrap_err(), Refusal::Hidden);
    let shown = |ui: &mut Ui<&'static str>, key: &str| {
        ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some(key)).map_or(Rect::ZERO, |node| node.rect)
    };
    assert!(shown(&mut ui, "back").is_empty());
    let there = shown(&mut ui, "front");
    assert!((there.center().x - 200.0).abs() < 1.0 && (there.width - 153.0).abs() < 2.0, "{there:?}");

    turned(&world, &screen, FRONT);
    assert_eq!(ui.click_key("back").messages, ["back"]);
    assert!(shown(&mut ui, "front").is_empty());
}

#[test]
fn what_is_half_way_round_the_edge_is_pressed_on_the_half_that_shows() {
    // The edge is at 600.
    let (mut ui, ..) = page(BACK, column().fill().child(at(560.0, 200).key("edge").on_press("edge")));
    assert_eq!(ui.click_key("edge").messages, ["edge"]);
}

#[test]
fn a_drag_past_the_edge_goes_on_as_fast_as_most_of_it_does() {
    let pad = column().fill().on_pointer(|event: &PointerEvent| event.local.x);
    let (mut ui, ..) = page(BACK, pad);
    let start = mouse(&mut ui, Some(true), 200.0, 200.0).messages[0];
    let edge = mouse(&mut ui, None, 400.0, 200.0).messages[0];
    let past = mouse(&mut ui, None, 450.0, 200.0).messages[0];
    assert!((start - 400.0).abs() < 0.5 && (edge - 600.0).abs() < 0.5, "{start} {edge}");
    assert!((past - 650.0).abs() < 0.5, "{past}");
}

#[test]
fn a_drag_goes_over_where_its_sides_meet() {
    fn goes(left: f32, from: f32, to: f32) -> f32 {
        let (mut ui, ..) =
            page(FRONT, column().fill().child(at(left, 100).on_pointer(|event: &PointerEvent| event.local.x)));
        let start = mouse(&mut ui, Some(true), from, 200.0).messages[0];
        mouse(&mut ui, None, to, 200.0).messages[0] - start
    }
    // What's from 700 to 800 is just to the left of the middle of what shows.
    let went = goes(700.0, 160.0, 240.0);
    assert!((went - 51.3).abs() < 0.5, "{went}");
    let went = goes(0.0, 240.0, 160.0);
    assert!((went + 51.3).abs() < 0.5, "{went}");
}

#[test]
fn a_swipe_goes_on_all_the_way_round() {
    let follow = |swipe: &Swipe| swipe.moved;
    let (mut ui, ..) = page(FRONT, column().fill().on_swipe(SwipeWay::Sideways, follow));
    let mut went = Vec::new();
    mouse(&mut ui, Some(true), 50.0, 200.0);
    // Most of the way is past the edge, where it's 800 round.
    for along in 1..=120 {
        went.extend(mouse(&mut ui, None, 50.0 + along as f32 * 10.0, 200.0).messages);
    }
    assert!(went.is_sorted() && *went.last().unwrap() > 1000.0, "{went:?}");
}

#[test]
fn a_flick_at_the_edge_is_no_faster_than_in_the_middle() {
    let speed = |from: f32| {
        let (mut ui, ..) = page(BACK, column().fill().on_swipe(SwipeWay::Sideways, |swipe: &Swipe| swipe.speed));
        mouse(&mut ui, Some(true), from, 200.0);
        let mut last = 0.0;
        for along in 1..=5 {
            ui.tick(1.0 / 60.0);
            last = mouse(&mut ui, None, from + along as f32 * 8.0, 200.0).messages.last().copied().unwrap_or(last);
        }
        last
    };
    let (middle, edge) = (speed(180.0), speed(358.0));
    assert!(middle > 200.0 && edge < middle * 1.7, "{middle} and {edge}");
}

#[test]
fn it_scrolls_under_a_finger() {
    let rows = scroll().key("list").fill().children((0..100).map(|_| column().height(50)));
    let (mut ui, ..): (Ui<()>, _, _) = page(BACK, rows);
    let (pointer, kind) = (PointerId(1), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: Point::new(200.0, 300.0), kind });
    for y in [280.0, 200.0, 100.0] {
        ui.handle(Event::PointerMove { pointer, position: Point::new(200.0, y), kind });
    }
    assert!((ui.scroll_offset("list") - 200.0).abs() < 1.0, "{}", ui.scroll_offset("list"));
}

/// Where the thing that's carried is drawn, from where it's laid out.
fn carried(screen: &Panel) -> Option<Point> {
    screen.shown().commands.iter().find_map(|command| match command {
        DrawCommand::PushTransform { transform, still: false, .. } => {
            Some(transform.apply(Point::new(400.0, 200.0))? - Point::new(400.0, 200.0))
        }
        _ => None,
    })
}

#[test]
fn what_nothing_took_goes_straight_back_from_where_it_was_let_go_of() {
    let item = || -> Element<()> { column().fill().child(at(350.0, 100).drag_item("thing")) };
    let slanted = Projection([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.9, 1.0]);
    for bent in [false, true] {
        let (mut ui, world, screen) = page(BACK, item());
        if !bent {
            world.set_shows([Shows::flat(&Picture::from(&screen), slanted, WHOLE)]);
        }
        let (from, to) = if bent { ((200.0, 200.0), (300.0, 250.0)) } else { ((140.0, 140.0), (200.0, 200.0)) };
        mouse(&mut ui, Some(true), from.0, from.1);
        mouse(&mut ui, None, to.0, to.1);
        ui.tick(1.0);
        ui.display_list();
        let held = carried(&screen).unwrap();
        mouse(&mut ui, Some(false), to.0, to.1);
        ui.display_list();
        let let_go = carried(&screen).unwrap();
        assert!((held - let_go).length() < 12.0, "{held:?} then {let_go:?}, bent: {bent}");
    }
}

#[test]
fn what_is_carried_over_where_the_sides_meet_goes_back_the_short_way() {
    let (mut ui, _, screen) = page(FRONT, column().fill().child(at::<()>(0.0, 100).drag_item("thing")));
    mouse(&mut ui, Some(true), 230.0, 200.0);
    for along in [220.0, 200.0, 170.0] {
        mouse(&mut ui, None, along, 200.0);
    }
    mouse(&mut ui, Some(false), 170.0, 200.0);
    ui.display_list();
    let way = carried(&screen).unwrap();
    assert!(way.x < 0.0 && way.x > -60.0, "{way:?}");
}

#[test]
fn what_is_partly_past_the_edge_of_the_window_is_pressed_where_it_shows() {
    let screen = Panel::new(400, 400);
    let world = Picture::new(());
    // Twice as large as the window, from its middle.
    let place = Projection::scale(Point::new(2.0, 2.0)).then(Projection::translate(Point::new(0.5, 0.0)));
    world.set_shows([Shows::flat(&Picture::from(&screen), place, WHOLE)]);
    let button = at(60.0, 200).key("button").on_press("pressed");
    let page = stack().fill().child(picture(&world).fill()).child(panel(&screen).child(column().fill().child(button)));
    assert_eq!(Ui::new(ROOM, page).click_key("button").messages, ["pressed"]);
}

#[test]
fn the_less_deep_of_two_is_pressed_whichever_is_given_first() {
    let (one, other) = (Panel::new(100, 100), Panel::new(100, 100));
    let world = Picture::new(());
    let on = |screen: &Panel, said: &'static str| panel(screen).child(column().fill().on_press(said));
    // One leans away to the right, and the other doesn't.
    let leans = Shows::flat(&Picture::from(&one), Projection::IDENTITY, WHOLE).deep([0.2, 0.6, 0.0]);
    let stands = Shows::flat(&Picture::from(&other), Projection::IDENTITY, WHOLE).deep([0.5, 0.0, 0.0]);
    for shows in [[leans.clone(), stands.clone()], [stands, leans]] {
        world.set_shows(shows);
        let page = stack().fill().child(picture(&world).fill()).child(on(&one, "leans")).child(on(&other, "stands"));
        let mut ui = Ui::new(ROOM, page);
        assert_eq!(ui.click(Point::new(50.0, 200.0)).messages, ["leans"]);
        assert_eq!(ui.click(Point::new(350.0, 200.0)).messages, ["stands"]);
    }
}
