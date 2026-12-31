use std::time::{Duration, Instant};

use guipui::component::focus_key;
use guipui::element::*;
use guipui::event::*;
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::paint::display::Scrollbars;
use guipui::paint::shader::{Effect, Overlay, Shader};
use guipui::style::{Align, Float, Justify};
use guipui::tracks::Tracks;
use guipui::ui::Ui;

const SCREEN: Size = Size { width: 400.0, height: 400.0 };
const MOUSE: PointerId = PointerId::MOUSE;
fn down<M: Clone + 'static>(ui: &mut Ui<M>, x: f32, y: f32) -> Vec<M> {
    ui.handle(Event::PointerDown { pointer: MOUSE, position: Point::new(x, y), kind: PointerKind::Mouse }).messages
}
fn to<M: Clone + 'static>(ui: &mut Ui<M>, x: f32, y: f32) -> Vec<M> {
    ui.handle(Event::PointerMove { pointer: MOUSE, position: Point::new(x, y), kind: PointerKind::Mouse }).messages
}
fn up<M: Clone + 'static>(ui: &mut Ui<M>, x: f32, y: f32) -> Vec<M> {
    ui.handle(Event::PointerUp { pointer: MOUSE, position: Point::new(x, y) }).messages
}

type Heard = (PointerPhase, usize, usize);
fn heard(event: &CellEvent) -> Heard {
    (event.phase, event.row, event.column)
}
fn table(rows: usize) -> Element<Heard> {
    let cell = |row: usize, column: usize| text(format!("{row}:{column}")).key(format!("{row}:{column}"));
    grid(Tracks::uniform(rows, 20.0), Tracks::uniform(100, 50.0), cell).key("table").pin(1, 1).fill().on_cells(heard)
}

#[test]
fn dragging_along_the_headings_leaves_the_rows_where_they_are() {
    let mut ui = Ui::new(Size::new(300.0, 200.0), table(10_000));
    ui.scroll_to("table", 5000.0);
    assert_eq!(down(&mut ui, 60.0, 10.0), [(PointerPhase::Down, 0, 1)]);
    to(&mut ui, 160.0, 10.0);
    for _ in 0..60 {
        ui.tick(1.0 / 60.0);
    }
    assert_eq!(ui.scroll_offset("table"), 5000.0);
}

#[test]
fn a_pinned_row_is_in_view_already() {
    let mut ui = Ui::new(Size::new(300.0, 200.0), table(10_000));
    ui.scroll_to("table", 5000.0);
    assert!(ui.scroll_to_cell("table", 0, 40));
    assert_eq!(ui.scroll_offset("table"), 5000.0);
}

#[test]
fn a_row_that_went_away_is_not_told_of() {
    let mut ui = Ui::new(Size::new(300.0, 200.0), table(9));
    assert_eq!(down(&mut ui, 60.0, 170.0), [(PointerPhase::Down, 8, 1)]);
    ui.set_root(table(3));
    for (_, row, _) in up(&mut ui, 60.0, 170.0) {
        assert!(row < 3, "{row}");
    }
}

#[test]
fn a_menu_beside_a_list_is_pressed_and_not_its_bar() {
    let menu = |float: Float| row().key("item").size(100, 100).background(Color::WHITE).on_press("chosen").float(float);
    for (float, place) in [(Float::right(), 0), (Float::below(), 9)] {
        for x in [5.0, 50.0, 97.0] {
            let rows = (0..100).map(|at| row().size(100, 20).children((at == place).then(|| menu(float))));
            let rows = scroll().key("rows").size(100, 200).children(rows);
            let mut ui: Ui<&str> = Ui::new(SCREEN, row().fill().align(Align::Start).child(rows));
            ui.set_scrollbars(Some(Scrollbars::default()));
            let at = ui.rect("item");
            assert_eq!(ui.click(Point::new(at.x + x, at.y + 50.0)).messages, ["chosen"], "{x}");
            assert_eq!(ui.scroll_offset("rows"), 0.0);
        }
    }
}

#[test]
fn pressing_between_the_rows_of_a_menu_does_not_reach_the_button_it_is_from() {
    let menu = scroll()
        .key("menu")
        .size(100, 100)
        .background(Color::WHITE)
        .float(Float::below())
        .child(row().size(100, 20).on_press("choice"))
        .child(row().size(100, 300));
    let opener = row()
        .key("opener")
        .size(100, 20)
        .on_press("opener")
        .drag_item("card")
        .on_pointer(|event: &PointerEvent| (event.phase == PointerPhase::Down).then_some("pointer"))
        .child(menu);
    let mut ui: Ui<&str> = Ui::new(Size::new(400.0, 400.0), column().fill().child(opener));
    let at = ui.rect("menu");
    assert_eq!(ui.click(Point::new(at.x + 50.0, at.y + 60.0)).messages, [""; 0]);
}

fn mirrored(at: Point, _: &[f32; 8]) -> Point {
    Point::new(1.0 - at.x, at.y)
}

#[test]
fn a_notch_is_unbent_as_a_scroll_is() {
    let half = |key: &str| list(100, 20, |_| row()).key(key).size(150, 200);
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), row().fill().child(half("left")).child(half("right")));
    let effect = Effect::new(Shader::new("fn shade() {}"));
    ui.set_overlay(Some(Overlay { effect, bend: Some(mirrored) }));
    let (position, delta) = (Point::new(20.0, 50.0), Point::new(0.0, 40.0));
    ui.handle(Event::Scroll { position, delta });
    assert_eq!((ui.scroll_offset("left"), ui.scroll_offset("right")), (0.0, 40.0));
    ui.handle(Event::Notch { position, delta });
    assert_eq!((ui.scroll_offset("left"), ui.scroll_offset("right")), (0.0, 80.0));
}

#[test]
fn past_the_last_row() {
    let cell = |_: usize, _: usize| row::<()>();
    let table = grid(Tracks::uniform(100, 20.0), Tracks::uniform(2, 50.0), cell).key("table").headings(1).fill();
    let mut ui = Ui::new(Size::new(300.0, 200.0), table);
    assert!(!ui.scroll_to_row("table", usize::MAX));
}

#[test]
fn arrows_in_a_menu_stay_in_the_menu() {
    let item = |key: &str| row().key(key).size(100, 20).on_press("chosen");
    let menu = column().children(["one", "two"].map(item)).float(Float::below()).focus_scope().on_dismiss("closed");
    let opener = row().key("opener").size(100, 20).on_press("open").child(menu);
    let tree = column().fill().on_nav(|_| Some("tree")).child(opener);
    let mut ui: Ui<&str> = Ui::new(SCREEN, tree);
    ui.display_list();
    assert_eq!(ui.focused_key().as_deref(), Some("one"));
    let told = ui.nav(Direction::Down).messages;
    assert_eq!((told, ui.focused_key().as_deref()), (vec!["closed"; 0], Some("two")));
}

#[test]
fn a_dialog_from_a_cell_does_not_press_the_cells() {
    let dialog = || {
        column::<(usize, usize)>()
            .key("dialog")
            .size(200, 200)
            .background(Color::WHITE)
            .blocks_pointer(true)
            .float(Float::screen())
            .focus_scope()
            .child(text("Sure?"))
    };
    let cells = grid(Tracks::uniform(50, 20.0), Tracks::uniform(4, 50.0), move |line, _| {
        row().children((line == 3).then(dialog))
    });
    let mut ui = Ui::new(SCREEN, cells.fill().on_cells(|event: &CellEvent| (event.row, event.column)));
    let at = ui.rect("dialog").center();
    assert_eq!(ui.click(at).messages, []);
}

#[derive(Clone, Debug, PartialEq)]
enum Told {
    First,
    Second,
}

#[test]
fn the_focus_waits_for_every_message_of_the_press() {
    let page = |shows: bool| {
        column::<Told>()
            .size(300, 200)
            .child(row().key("button").size(300, 20).on_press(((Told::First, Told::Second), focus_key("name"))))
            .child(shows.then(|| input("").key("name").size(300, 20)))
    };
    let mut ui = Ui::new(SCREEN, page(false));
    for message in ui.click_key("button").messages {
        ui.set_root(page(message == Told::Second));
    }
    ui.display_list();
    assert_eq!(ui.focused_key().as_deref(), Some("name"));
}

#[test]
fn a_control_that_goes_while_held_is_let_go_of() {
    let page = |shows: bool| {
        let slider = || {
            row()
                .key("slider")
                .size(100, 20)
                .on_pointer(|event: &PointerEvent| (event.phase != PointerPhase::Up).then_some("moved"))
        };
        column().fill().on_let_go("let go").child(shows.then(slider))
    };
    let mut ui = Ui::new(SCREEN, page(true));
    let (pointer, kind, position) = (PointerId::MOUSE, PointerKind::Mouse, Point::new(10.0, 10.0));
    assert_eq!(ui.handle(Event::PointerDown { pointer, position, kind }).messages, ["moved"]);
    ui.set_root(page(false));
    assert_eq!(ui.handle(Event::PointerUp { pointer, position }).messages, ["let go"]);
}

#[test]
fn a_place_that_is_no_number_is_not_kept() {
    let mut ui: Ui<()> = Ui::new(SCREEN, list(1000, 20, |_| row()).key("rows").fill());
    ui.scroll_to("rows", f64::NAN);
    ui.scroll_by(Point::new(10.0, 10.0), 40.0);
    assert_eq!(ui.scroll_offset("rows"), 40.0);
}

/// It took a quarter of a second when what's in the dialog was counted for each button.
#[test]
fn keys_are_quick_in_a_dialog_with_thousands_of_buttons() {
    let button = |_| row::<()>().size(10, 1).on_press(());
    let dialog = column().child(column().children((0..8000).map(button))).focus_scope();
    let dialog = (0..5).fold(dialog, |inner, _| column().child(inner)).float(Float::screen());
    let mut ui = Ui::new(SCREEN, stack().fill().child(dialog).child(row().size(5, 5)));
    ui.display_list();
    ui.handle(Event::Modifiers(Modifiers { control: true, ..Modifiers::NONE }));
    let quickest = (0..5).map(|_| {
        let began = Instant::now();
        ui.handle(Event::Key(Key::Character('k')));
        began.elapsed()
    });
    assert!(quickest.min().unwrap() < Duration::from_millis(60));
}

#[test]
fn a_menu_from_the_end_of_a_row_in_a_side_list_is_pressed() {
    let menu = || {
        column()
            .key("menu")
            .size(160, 90)
            .background(Color::WHITE)
            .on_dismiss("closed")
            .focus_scope()
            .child(row().key("rename").size(160, 30).on_press("rename"))
            .child(row().key("delete").size(160, 30).on_press("delete"))
            .float(Float::below())
    };
    let line = |at: usize| {
        row()
            .size(200, 30)
            .justify(Justify::End)
            .child(row().size(30, 30).on_press("more").children((at == 1).then(menu)))
    };
    let side = scroll().key("side").size(200, 400).children((0..100).map(line));
    let mut ui: Ui<&str> = Ui::new(Size::new(800.0, 400.0), row().fill().align(Align::Start).child(side));
    ui.set_scrollbars(Some(Scrollbars::default()));
    assert_eq!((ui.click_key("rename").messages, ui.scroll_offset("side")), (vec!["rename"], 0.0));
}

#[test]
fn a_press_on_a_row_that_is_then_carried_ends() {
    let rows = list(100, 20, |at| row().size(100, 20).drag_item(format!("{at}"))).fill();
    let mut ui = Ui::new(Size::new(300.0, 200.0), rows.on_cells(|event: &CellEvent| event.phase));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let mut told = ui.handle(Event::PointerDown { pointer, position: Point::new(10.0, 10.0), kind }).messages;
    for y in [20.0, 50.0, 90.0] {
        told.extend(ui.handle(Event::PointerMove { pointer, position: Point::new(10.0, y), kind }).messages);
    }
    told.extend(ui.handle(Event::PointerUp { pointer, position: Point::new(10.0, 90.0) }).messages);
    assert_eq!((told.first(), told.last()), (Some(&PointerPhase::Down), Some(&PointerPhase::Up)), "{told:?}");
}
