use std::f32::consts::{FRAC_PI_2, PI};

use guipui::element::{Element, column, scroll, stack, text};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Transform;
use guipui::paint::display::DrawCommand;
use guipui::paint::projection::{Projection, Turn};
use guipui::ui::Ui;

const ROOM: Size = Size { width: 200.0, height: 200.0 };

fn near(one: [f32; 3], two: [f32; 3]) -> bool {
    one.iter().zip(two).all(|(one, two)| (one - two).abs() < 1e-3)
}

fn turned(turn: Turn) -> Transform {
    Transform { turn, distance: 400.0, ..Transform::default() }
}

#[test]
fn turns_go_the_way_they_say() {
    let front = [0.0, 0.0, 1.0];
    assert!(near(Turn::across(FRAC_PI_2).apply(front), [1.0, 0.0, 0.0]));
    assert!(near(Turn::down(FRAC_PI_2).apply(front), [0.0, 1.0, 0.0]));
    assert!(near(Turn::round(FRAC_PI_2).apply([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]), "clockwise, with down as down");
    let both = Turn::across(FRAC_PI_2).then(Turn::round(FRAC_PI_2));
    assert!(near(both.apply(front), [0.0, 1.0, 0.0]), "one after the other");
    assert!(near(both.then(both.back()).apply([0.3, 0.4, 0.5]), [0.3, 0.4, 0.5]));
    let half = Turn::NONE.toward(Turn::across(FRAC_PI_2), 0.5).apply(front);
    assert!(near(half, Turn::across(FRAC_PI_2 / 2.0).apply(front)));
}

#[test]
fn a_projection_undoes_and_holds_what_it_shows() {
    let rect = Rect::new(20.0, 30.0, 100.0, 80.0);
    let transform =
        Transform { rotate: 0.3, scale: Point::new(1.2, 0.8), ..turned(Turn::across(0.7).then(Turn::down(0.4))) };
    let projection = transform.projection(&rect);
    let back = projection.inverse().unwrap();
    for at in [Point::new(20.0, 30.0), Point::new(70.0, 70.0), Point::new(119.0, 42.0)] {
        let shown = projection.apply(at).unwrap();
        let undone = back.apply(shown).unwrap();
        assert!((undone.x - at.x).abs() < 0.01 && (undone.y - at.y).abs() < 0.01, "{at:?} {undone:?}");
        assert!(projection.bounds(&rect).unwrap().contains(shown));
    }
    let middle = projection.apply(rect.center()).unwrap();
    assert!((middle.x - 70.0).abs() < 0.01 && (middle.y - 70.0).abs() < 0.01, "it turns about its middle");
    assert_eq!(Transform::default().projection(&rect), Projection::IDENTITY);
}

#[test]
fn the_near_edge_shows_longer() {
    let rect = Rect::new(50.0, 50.0, 100.0, 100.0);
    let projection = turned(Turn::across(0.8)).projection(&rect);
    let tall =
        |x: f32| projection.apply(Point::new(x, 150.0)).unwrap().y - projection.apply(Point::new(x, 50.0)).unwrap().y;
    assert!(tall(50.0) > 105.0 && tall(150.0) < 95.0, "turned to the right, its left is nearer");
}

#[test]
fn what_is_turned_is_pressed_where_it_shows() {
    let button =
        |key: &'static str, transform: Transform| column().key(key).size(100, 100).on_press(key).transform(transform);
    let press = |turn: Turn, x: f32| {
        let root: Element<&str> = column().pad(50).child(button("card", turned(turn)));
        Ui::new(ROOM, root).click(Point::new(x, 100.0)).messages
    };
    assert_eq!(press(Turn::NONE, 55.0), ["card"]);
    assert_eq!(press(Turn::across(1.2), 55.0), Vec::<&str>::new(), "it's narrower now");
    assert_eq!(press(Turn::across(1.2), 95.0), ["card"]);
    assert_eq!(press(Turn::across(PI), 95.0), ["card"], "from behind");
}

#[test]
fn what_faces_away_is_nowhere_when_it_has_one_side() {
    let side = |key: &'static str, turn: Turn| {
        let transform = Transform { one_sided: true, lift: 50.0, ..turned(turn) };
        column().key(key).size(100, 100).on_press(key).transform(transform)
    };
    let root =
        || column().pad(50).child(stack().child(side("front", Turn::NONE)).child(side("back", Turn::across(PI))));
    let mut ui = Ui::new(ROOM, root());
    assert_eq!(ui.click(Point::new(100.0, 100.0)).messages, ["front"]);
}

#[test]
fn clips_turn_with_what_they_are_in() {
    let within = column().size(100, 20).clip().child(column().key("tall").size(100, 90).shrink(0).on_press("tall"));
    let root = column().pad(50).child(
        column().size(100, 100).child(within).transform(Transform { rotate: FRAC_PI_2, ..Transform::default() }),
    );
    let mut ui = Ui::new(ROOM, root);
    assert_eq!(ui.click(Point::new(140.0, 100.0)).messages, ["tall"], "its top is at the right");
    assert_eq!(ui.click(Point::new(100.0, 60.0)).messages, Vec::<&str>::new());
    assert_eq!(ui.click(Point::new(110.0, 100.0)).messages, Vec::<&str>::new(), "clipped");
}

#[test]
fn what_is_moved_into_view_shows_whole_and_can_be_pressed() {
    let down = Transform { translate: Point::new(0.0, 300.0), ..Transform::default() };
    let face = column().key("card").size(100, 60).on_press("card").transform(down).child(text("face"));
    let table = stack().size(200, 600).child(face);
    let mut ui: Ui<&str> = Ui::new(ROOM, scroll().key("page").size(200, 200).child(table));
    assert!(ui.visible_texts().is_empty(), "it's below the page");
    ui.scroll_by(Point::new(50.0, 50.0), 250.0);
    assert_eq!(ui.scroll_offset("page"), 250.0);
    assert_eq!(ui.visible_texts(), ["face"], "though where it was laid out has gone by");
    assert!(ui.display_list().iter().any(|command| matches!(command, DrawCommand::Text { .. })));
    assert_eq!(ui.click(Point::new(50.0, 80.0)).messages, ["card"]);
    assert!(ui.click(Point::new(50.0, 20.0)).messages.is_empty());
}

#[test]
fn a_page_scrolls_to_where_something_shows() {
    let down = Transform { translate: Point::new(0.0, 300.0), ..Transform::default() };
    let card = column().key("card").size(100, 60).on_press("card").transform(down);
    let mut ui: Ui<&str> = Ui::new(ROOM, scroll().key("page").size(200, 200).child(stack().size(200, 600).child(card)));
    ui.focus_key("card");
    ui.run(1.0);
    let top = 300.0 - ui.scroll_offset("page");
    assert!((0.0..=140.0).contains(&top), "{top}");
}
