use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use guipui::element::{Element, column, grid, text};
use guipui::event::{Direction, Event};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::tracks::Tracks;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pick(usize, usize),
}

const ROWS: usize = 1000;
const COLUMNS: usize = 500;

fn cell(row: usize, across: usize) -> Element<Msg> {
    column()
        .key(format!("cell-{row}-{across}"))
        .background(Color::BLACK)
        .on_press(Msg::Pick(row, across))
        .child(text(format!("{row}:{across}")))
}

fn table(pinned_rows: usize, pinned_columns: usize) -> Ui<Msg> {
    let cells = grid(Tracks::uniform(ROWS, 30.0), Tracks::uniform(COLUMNS, 100.0), cell)
        .key("grid")
        .pin(pinned_rows, pinned_columns)
        .expand(1);
    Ui::new(Size::new(400.0, 300.0), column().size(400, 300).child(cells))
}

fn wheel(ui: &mut Ui<Msg>, x: f32, y: f32) {
    ui.handle(Event::Scroll { position: Point::new(200.0, 150.0), delta: Point::new(x, y) });
}

#[test]
fn only_cells_near_the_viewport_exist() {
    let mut ui = table(0, 0);
    let nodes = ui.layout().nodes.len();
    assert!(nodes < 300, "{nodes} nodes for half a million cells");
    assert_eq!(ui.rect("cell-0-0"), Rect::new(0.0, 0.0, 100.0, 30.0));
    assert_eq!(ui.rect("cell-2-3"), Rect::new(300.0, 60.0, 100.0, 30.0));
    assert!(ui.find("cell-50-0").is_none());
}

#[test]
fn it_scrolls_both_ways() {
    let mut ui = table(0, 0);
    wheel(&mut ui, 250.0, 45.0);
    assert_eq!(ui.rect("cell-2-3"), Rect::new(50.0, 15.0, 100.0, 30.0));
    assert!(ui.find("cell-0-0").is_none(), "cells scrolled well away are let go");
    wheel(&mut ui, 1.0e9, 1.0e9);
    let last = ui.rect(&format!("cell-{}-{}", ROWS - 1, COLUMNS - 1));
    assert_eq!((last.right(), last.bottom()), (400.0, 300.0));
}

#[test]
fn a_drag_scrolls_the_way_it_goes() {
    let mut ui = table(0, 0);
    ui.drag(Point::new(300.0, 150.0), Point::new(100.0, 160.0), 8);
    assert_eq!(ui.rect("cell-0-2").x, 0.0);
    assert_eq!(ui.rect("cell-0-2").y, 0.0);
}

#[test]
fn pinned_rows_and_columns_stay_put() {
    let mut ui = table(1, 1);
    wheel(&mut ui, 250.0, 45.0);
    assert_eq!(ui.rect("cell-0-0"), Rect::new(0.0, 0.0, 100.0, 30.0), "the corner never moves");
    assert_eq!(ui.rect("cell-0-4").x, 150.0, "a header moves sideways with its column");
    assert_eq!(ui.rect("cell-0-4").y, 0.0);
    assert_eq!(ui.rect("cell-5-0"), Rect::new(0.0, 105.0, 100.0, 30.0), "and a row's label up and down with its row");
    let body = ui.find("cell-2-3").unwrap();
    assert_eq!(body.rect, Rect::new(50.0, 15.0, 100.0, 30.0));
    assert_eq!(body.visible_rect(), Rect::new(100.0, 30.0, 50.0, 15.0));
    wheel(&mut ui, 1.0e9, 1.0e9);
    let last = ui.rect(&format!("cell-{}-{}", ROWS - 1, COLUMNS - 1));
    assert_eq!((last.right(), last.bottom()), (400.0, 300.0));
}

#[test]
fn clicks_go_to_the_pinned_cell_on_top() {
    let mut ui = table(1, 1);
    wheel(&mut ui, 250.0, 45.0);
    assert_eq!(ui.click(Point::new(50.0, 100.0)).messages, [Msg::Pick(4, 0)]);
    assert_eq!(ui.click(Point::new(120.0, 10.0)).messages, [Msg::Pick(0, 3)]);
    assert_eq!(ui.click(Point::new(120.0, 40.0)).messages, [Msg::Pick(2, 3)]);
}

#[test]
fn cells_already_built_are_not_built_again_as_it_scrolls() {
    let built = Arc::new(AtomicUsize::new(0));
    let count = built.clone();
    let counted = move |row, across| {
        count.fetch_add(1, Ordering::Relaxed);
        cell(row, across)
    };
    let cells = grid(Tracks::uniform(ROWS, 30.0), Tracks::uniform(COLUMNS, 100.0), counted).expand(1);
    let mut ui = Ui::new(Size::new(400.0, 300.0), column().size(400, 300).child(cells));
    ui.layout();
    let first = built.swap(0, Ordering::Relaxed);
    wheel(&mut ui, 0.0, 30.0);
    ui.layout();
    let after = built.load(Ordering::Relaxed);
    assert!(after > 0 && after <= first / 6, "one new row of cells, not {after} of {first}");
}

#[test]
fn navigation_walks_cells_and_scrolls_to_keep_up() {
    let mut ui = table(1, 1);
    ui.focus_key("cell-1-1");
    for _ in 0..20 {
        ui.nav(Direction::Down);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("cell-21-1"));
    let focused = ui.find("cell-21-1").unwrap();
    assert_eq!(focused.visible_rect(), focused.rect, "the focused cell is wholly in view");
    for _ in 0..10 {
        ui.nav(Direction::Right);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("cell-21-11"));
    let focused = ui.find("cell-21-11").unwrap();
    assert_eq!(focused.visible_rect(), focused.rect);
}

#[test]
fn columns_can_be_their_own_widths() {
    let columns = Tracks::sized([50.0, 200.0, 80.0]);
    let cells = grid(Tracks::uniform(10, 30.0), columns, cell).expand(1);
    let mut ui = Ui::new(Size::new(400.0, 300.0), column().size(400, 300).child(cells));
    assert_eq!(ui.rect("cell-1-1"), Rect::new(50.0, 30.0, 200.0, 30.0));
    assert_eq!(ui.rect("cell-1-2"), Rect::new(250.0, 30.0, 80.0, 30.0));
}

fn thumbs(ui: &mut Ui<Msg>) -> Vec<Rect> {
    let commands = ui.display_list();
    let grey = guipui::paint::display::Scrollbars::default();
    let rects = commands.iter().filter_map(|command| match command {
        guipui::paint::display::DrawCommand::Rect { rect, fill, .. } if *fill == grey.thumb || *fill == grey.active => {
            Some(*rect)
        }
        _ => None,
    });
    rects.collect()
}

#[test]
fn scrollbars_show_where_the_region_is_and_can_be_dragged() {
    let mut ui = table(0, 0);
    assert!(thumbs(&mut ui).is_empty(), "no bars unless asked for");
    ui.set_scrollbars(Some(guipui::paint::display::Scrollbars::default()));
    let [down, across] = thumbs(&mut ui)[..] else { panic!("a grid has a bar each way") };
    // 300 of 30,000 tall would be a 3px thumb, so it's held at the shortest a thumb gets.
    assert_eq!(down, Rect::new(392.0, 0.0, 6.0, 24.0));
    assert_eq!(across, Rect::new(0.0, 292.0, 24.0, 6.0));
    let (pointer, kind) = (guipui::event::PointerId::MOUSE, guipui::event::PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position: Point::new(395.0, 12.0), kind });
    ui.handle(Event::PointerMove { pointer, position: Point::new(395.0, 150.0), kind });
    ui.handle(Event::PointerUp { pointer, position: Point::new(395.0, 150.0) });
    assert_eq!(ui.scroll_offset("grid"), (ROWS as f64 * 30.0 - 300.0) * 0.5);
    ui.handle(Event::PointerDown { pointer, position: Point::new(395.0, 288.0), kind });
    ui.handle(Event::PointerUp { pointer, position: Point::new(395.0, 288.0) });
    assert_eq!(ui.scroll_offset("grid"), ROWS as f64 * 30.0 - 300.0);
}

#[test]
fn a_scrollbar_fades_until_it_is_needed() {
    let mut ui = table(0, 0);
    ui.set_scrollbars(Some(guipui::paint::display::Scrollbars::default()));
    let settle = |ui: &mut Ui<Msg>| (0..200).for_each(|_| drop(ui.tick(1.0 / 60.0)));
    assert_eq!(thumbs(&mut ui).len(), 2, "shown at first, so it's known there's more");
    settle(&mut ui);
    assert!(thumbs(&mut ui).is_empty() && !ui.animating());
    ui.scroll_by(Point::new(100.0, 100.0), 60.0);
    assert_eq!(thumbs(&mut ui).len(), 1, "only the way it scrolled");
    assert!(ui.animating());
    settle(&mut ui);
    let (pointer, kind) = (guipui::event::PointerId::MOUSE, guipui::event::PointerKind::Mouse);
    ui.handle(Event::PointerMove { pointer, position: Point::new(395.0, 100.0), kind });
    settle(&mut ui);
    assert_eq!(thumbs(&mut ui)[0].width, 10.0, "it grows under the pointer and stays");
    assert!(!ui.animating());
    ui.handle(Event::PointerLeave);
    settle(&mut ui);
    assert!(thumbs(&mut ui).is_empty());
}

#[test]
fn a_region_can_go_without_scrollbars() {
    let cells = grid(Tracks::uniform(ROWS, 30.0), Tracks::uniform(COLUMNS, 100.0), cell).scrollbars(false).expand(1);
    let mut ui = Ui::new(Size::new(400.0, 300.0), column().size(400, 300).child(cells));
    ui.set_scrollbars(Some(guipui::paint::display::Scrollbars::default()));
    assert!(thumbs(&mut ui).is_empty());
    assert_eq!(ui.click(Point::new(395.0, 12.0)).messages, [Msg::Pick(0, 3)]);
}

#[test]
fn a_stick_scrolls_the_focused_region_both_ways() {
    let mut ui = table(1, 1);
    ui.focus_key("cell-1-1");
    ui.scroll_focused_by(Point::new(250.0, 45.0));
    assert_eq!(ui.rect("cell-2-3"), Rect::new(50.0, 15.0, 100.0, 30.0));
}
