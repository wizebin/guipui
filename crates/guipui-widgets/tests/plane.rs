use std::sync::Arc;

use guipui::component::{Callback, Function};
use guipui::element::{Element, column, row, stack, strokes, text};
use guipui::event::{Direction, Event, Key, Shortcut};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::canvas::Path;
use guipui::paint::display::DrawCommand;
use guipui::paint::stroke::Stroke;
use guipui::ui::Ui;
use guipui_widgets::plane::{PlaneProps, View, plane};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pressed(usize),
    Seen(View),
}

const SIZE: Size = Size::new(600.0, 400.0);
const NOWHERE: Point = Point::new(5.0, 5.0);

/// A hundred by a hundred of them, each 80 by 40 and 100 apart.
fn props() -> PlaneProps<Msg> {
    let areas: Arc<[Rect]> = (0..10_000)
        .map(|place| Rect::new((place % 100) as f32 * 100.0, (place / 100) as f32 * 100.0, 80.0, 40.0))
        .collect();
    let item = Function::new(|place: usize| {
        row().background(Color::WHITE).child(text(place.to_string())).on_press(Msg::Pressed(place))
    });
    PlaneProps { view: Some(View::default()), ..PlaneProps::new("board", areas, item) }
}

fn ui(props: PlaneProps<Msg>) -> Ui<Msg> {
    let root: Element<Msg> = column().size(600, 400).child(plane(props));
    let mut ui = Ui::new(SIZE, root);
    ui.arrivals();
    ui
}

fn close(one: Point, other: Point) -> bool {
    (one - other).length() < 0.01
}

#[test]
fn only_what_is_near_the_view_is_made() {
    let mut ui = ui(props());
    let shown = ui.visible_texts();
    assert!(shown.contains(&"305".to_owned()) && shown.len() < 60, "{}", shown.len());
    assert_eq!(ui.click(Point::new(520.0, 310.0)).messages, [Msg::Pressed(305)]);
}

#[test]
fn it_is_dragged_by_what_is_between_things() {
    let areas: Arc<[Rect]> = [Rect::new(0.0, 0.0, 100.0, 50.0)].into();
    let item = Function::new(|place: usize| column().key("thing").on_press(Msg::Pressed(place)));
    let mut ui = ui(PlaneProps { on_view: Callback::new(Msg::Seen), ..PlaneProps::new("board", areas, item) });
    let before = ui.rect("board-0");
    let told = ui.drag_mouse(NOWHERE, Point::new(45.0, 25.0), 5).messages;
    assert_eq!(told.len(), 5);
    let Some(Msg::Seen(view)) = told.last() else { panic!("{told:?}") };
    assert!(close(view.corner, Point::new(250.0 + 40.0, 175.0 + 20.0)), "{view:?} {before:?}");
    assert_eq!(ui.click(Point::new(300.0, 200.0)).messages, [Msg::Pressed(0)]);
    ui.handle(Event::Scroll { position: NOWHERE, delta: Point::new(0.0, 100.0) });
    ui.handle(Event::Scroll { position: NOWHERE, delta: Point::new(0.0, 60.0) });
    assert_eq!(ui.click(Point::new(300.0, 40.0)).messages, [Msg::Pressed(0)]);
}

#[test]
fn it_shows_everything_until_it_is_moved() {
    let areas: Arc<[Rect]> = [Rect::new(-500.0, 0.0, 100.0, 100.0), Rect::new(900.0, 700.0, 100.0, 100.0)].into();
    let item = Function::new(|place: usize| text(format!("thing {place}")));
    let mut ui = ui(PlaneProps { overview: true, ..PlaneProps::new("board", areas, item) });
    assert_eq!(ui.visible_texts(), ["thing 0", "thing 1"]);
    ui.focus_key("board");
    for _ in 0..12 {
        ui.press_shortcut(&Shortcut::main(Key::Character('=')));
    }
    assert!(ui.visible_texts().is_empty(), "the middle is empty");
    let map = ui.rect("board-overview");
    ui.click(Point::new(map.x + 14.0, map.y + 24.0));
    assert_eq!(ui.visible_texts(), ["thing 0"]);
    ui.press_shortcut(&Shortcut::main(Key::Character('0')));
    assert_eq!(ui.visible_texts().len(), 2);
    ui.nav(Direction::Right);
    assert_eq!(ui.visible_texts().len(), 2);
}

#[test]
fn a_place_goes_there_and_back_and_stays_under_the_pointer() {
    let view = View { corner: Point::new(30.0, -20.0), zoom: 0.5 };
    let still = Point::new(200.0, 150.0);
    assert!(close(view.shown(view.place(still)), still));
    let nearer = view.zoomed(3.0, still, (0.1, 4.0));
    assert!(close(nearer.place(still), view.place(still)) && nearer.zoom == 1.5);
    assert_eq!(view.zoomed(100.0, still, (0.1, 4.0)).zoom, 4.0);
    let all = Rect::new(-300.0, 100.0, 5000.0, 80.0);
    let seen = View::fitting(all, SIZE, (0.01, 4.0)).seen(SIZE);
    assert!(seen.x < all.x && seen.right() > all.right() && close(seen.center(), all.center()));
}

#[test]
fn a_line_between_things_moves_with_them() {
    let under = Function::new(|_| {
        let line = Path::through(&[Point::new(80.0, 20.0), Point::new(100.0, 120.0)]);
        strokes([Stroke::new(&line, 2.0, Color::BLACK)])
    });
    let view = Some(View { corner: Point::new(-50.0, 10.0), zoom: 2.0 });
    let mut ui = ui(PlaneProps { under: Some(under), view, ..props() });
    let drawn = ui.display_list();
    assert!(drawn.iter().any(|command| matches!(command, DrawCommand::Strokes { .. })));
    ui.click(NOWHERE);
}

#[test]
fn a_plane_still_shows_with_handlers_of_its_users() {
    let areas = Arc::from([Rect::new(0.0, 0.0, 100.0, 60.0)]);
    let props = PlaneProps::new("plane", areas, Function::new(|_: usize| text("thing")));
    let board = plane(props).on_layout(|_| "laid").on_focus(|_| "focus");
    let mut ui = Ui::new(Size::new(400.0, 300.0), stack().fill().child(board));
    assert!(ui.run(0.3).contains(&"laid"));
    assert_eq!(ui.visible_texts(), ["thing"]);
    assert_eq!(ui.click_key("plane").messages, ["focus"]);
    assert!(ui.nav(Direction::Right).consumed, "it knows it has the focus");
}
