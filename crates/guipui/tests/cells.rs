use guipui::component::scroll_to_cell;
use guipui::element::{Element, column, grid, list, row, text};
use guipui::event::{CellEvent, Event, PointerId, PointerKind, PointerPhase};
use guipui::geometry::{Point, Size};
use guipui::tracks::Tracks;
use guipui::ui::Ui;

const MOUSE: PointerId = PointerId::MOUSE;

type Told = (PointerPhase, usize, usize);

fn made(root: Element<Told>) -> Ui<Told> {
    Ui::new(Size::new(300.0, 200.0), root)
}

fn told(event: &CellEvent) -> Option<Told> {
    (event.row > 0).then_some((event.phase, event.row, event.column))
}

/// Headings and a first column that stay put, and cells of 50 by 20.
fn table() -> Element<Told> {
    let cell = |row: usize, column: usize| text(format!("{row}:{column}")).key(format!("{row}:{column}"));
    grid(Tracks::uniform(10_000, 20.0), Tracks::uniform(100, 50.0), cell).key("table").pin(1, 1).fill().on_cells(told)
}

fn down(ui: &mut Ui<Told>, x: f32, y: f32) -> Vec<Told> {
    ui.handle(Event::PointerDown { pointer: MOUSE, position: Point::new(x, y), kind: PointerKind::Mouse }).messages
}

fn to(ui: &mut Ui<Told>, x: f32, y: f32) -> Vec<Told> {
    ui.handle(Event::PointerMove { pointer: MOUSE, position: Point::new(x, y), kind: PointerKind::Mouse }).messages
}

fn up(ui: &mut Ui<Told>, x: f32, y: f32) -> Vec<Told> {
    ui.handle(Event::PointerUp { pointer: MOUSE, position: Point::new(x, y) }).messages
}

#[test]
fn a_drag_hears_each_cell_it_gets_to() {
    let mut ui = made(table());
    assert_eq!(down(&mut ui, 60.0, 30.0), [(PointerPhase::Down, 1, 1)]);
    assert!(to(&mut ui, 70.0, 35.0).is_empty(), "it's still the same one");
    assert_eq!(to(&mut ui, 110.0, 70.0), [(PointerPhase::Move, 3, 2)]);
    assert_eq!(to(&mut ui, 10.0, 70.0), [(PointerPhase::Move, 3, 0)], "the first column, while it's where it belongs");
    assert_eq!(up(&mut ui, 10.0, 70.0), [(PointerPhase::Up, 3, 0)]);
    assert!(to(&mut ui, 200.0, 100.0).is_empty());
}

#[test]
fn a_press_that_did_nothing_is_not_followed() {
    let mut ui = made(table());
    assert!(down(&mut ui, 60.0, 5.0).is_empty(), "a heading");
    assert!(to(&mut ui, 60.0, 90.0).is_empty());
    assert!(up(&mut ui, 60.0, 90.0).is_empty());
}

#[test]
fn held_past_an_edge_it_goes_on_and_comes_back() {
    let mut ui = made(table());
    down(&mut ui, 60.0, 30.0);
    to(&mut ui, 340.0, 240.0);
    assert!(ui.animating());
    let mut last = (1, 1);
    for _ in 0..60 {
        for (phase, row, column) in ui.tick(1.0 / 60.0) {
            assert!(phase == PointerPhase::Move && row >= last.0 && column >= last.1);
            last = (row, column);
        }
    }
    assert!(last.0 > 20 && last.1 > 8, "{last:?}");
    let over_the_heading = to(&mut ui, 60.0, 5.0);
    let (_, row, _) = over_the_heading[0];
    assert!(row > 10 && row < last.0, "the first in view, and not the heading: {row}");
    for _ in 0..180 {
        ui.tick(1.0 / 60.0);
    }
    assert_eq!(ui.scroll_offset("table"), 0.0);
    up(&mut ui, 60.0, 5.0);
    assert!(!ui.animating());
}

#[test]
fn a_finger_scrolls_and_only_a_tap_is_heard() {
    let mut ui = made(table());
    let (pointer, kind) = (PointerId(1), PointerKind::Touch);
    let press = |position: Point| Event::PointerDown { pointer, position, kind };
    assert!(ui.handle(press(Point::new(60.0, 100.0))).messages.is_empty());
    assert!(ui.handle(Event::PointerMove { pointer, position: Point::new(60.0, 40.0), kind }).messages.is_empty());
    assert!(ui.handle(Event::PointerUp { pointer, position: Point::new(60.0, 40.0) }).messages.is_empty());
    assert!(ui.scroll_offset("table") > 0.0);
    let mut ui = made(table());
    ui.handle(press(Point::new(60.0, 30.0)));
    let tapped = ui.handle(Event::PointerUp { pointer, position: Point::new(60.0, 30.0) }).messages;
    assert_eq!(tapped, [(PointerPhase::Down, 1, 1), (PointerPhase::Up, 1, 1)]);
}

#[test]
fn rows_of_a_list_are_heard_too() {
    let mut ui = made(list(500, 20, |place| text(place.to_string())).fill().on_cells(told));
    assert_eq!(down(&mut ui, 60.0, 30.0), [(PointerPhase::Down, 1, 0)]);
    assert_eq!(to(&mut ui, 60.0, 90.0), [(PointerPhase::Move, 4, 0)]);
}

#[test]
fn a_cell_is_scrolled_to_both_ways() {
    let button = row().size(300, 20).on_press(scroll_to_cell("table", 500, 40));
    let mut ui = made(column().fill().child(button).child(table()));
    ui.click(Point::new(5.0, 5.0));
    ui.display_list();
    let shown = ui.rect("500:40");
    assert!(shown.right() <= 300.0 && shown.bottom() <= 200.0 && shown.x >= 50.0, "{shown:?}");
    assert!(ui.scroll_to_cell("table", 0, 0) && !ui.scroll_to_cell("table", 1, 100));
}

#[test]
fn a_press_where_there_are_no_cells_says_so() {
    let cells = grid(Tracks::uniform(3, 20.0), Tracks::uniform(2, 50.0), |_, _| row());
    let cells = cells.fill().on_cells(|event: &CellEvent| (event.row, event.column, event.inside));
    let mut ui = Ui::new(Size::new(300.0, 200.0), cells);
    assert_eq!(ui.click(Point::new(10.0, 150.0)).messages, [(2, 0, false); 2]);
    assert_eq!(ui.click(Point::new(200.0, 10.0)).messages, [(0, 1, false); 2]);
    assert_eq!(ui.click(Point::new(10.0, 10.0)).messages, [(0, 0, true); 2]);
}
