use std::sync::atomic::{AtomicUsize, Ordering};

use guipui::component::{Action, Function, IntoAction};
use guipui::element::{Element, column, grid, row, scroll, text};
use guipui::event::{CellEvent, Key, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::platform::MemoryClipboard;
use guipui::tracks::Tracks;
use guipui::ui::Ui;
use guipui_widgets::line_chart::{Line, LineChartProps, line_chart};
use guipui_widgets::table::{Cells, Column, Selects, TableProps, table};

const WINDOW: Size = Size::new(300.0, 200.0);

fn files(rows: Vec<&'static str>, selects: Selects) -> Element<usize> {
    let count = rows.len();
    let cells = Cells::of(rows, |rows, row, _| rows[row].to_string());
    let columns = vec![Column::new("name", 200.0)];
    column().size(300, 200).child(table(TableProps { selects, ..TableProps::new("files", columns, count, cells) }))
}

fn select_all_then_shrink_then_copy(selects: Selects) -> Option<String> {
    let clipboard = MemoryClipboard::default();
    let mut ui = Ui::new(WINDOW, files(vec!["one", "two", "three"], selects));
    ui.set_platform(clipboard.clone());
    ui.click(Point::new(50.0, 45.0));
    ui.run(0.1);
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    ui.run(0.1);
    ui.set_root(files(vec!["one", "two"], selects));
    ui.run(0.1);
    ui.press_shortcut(&Shortcut::main(Key::Character('c')));
    clipboard.contents()
}

#[test]
fn copying_all_rows_after_one_goes() {
    assert_eq!(select_all_then_shrink_then_copy(Selects::Rows).as_deref(), Some("one\ntwo"));
}

#[test]
fn copying_a_block_after_a_row_goes() {
    assert_eq!(select_all_then_shrink_then_copy(Selects::Block).as_deref(), Some("one\ntwo"));
}

static WRITTEN: AtomicUsize = AtomicUsize::new(0);

fn chart(last: f64) -> Element<()> {
    let lines = vec![Line::new("speed", vec![(0.0, 1.0), (1.0, last), (2.0, 3.0)])];
    let value = Function::new(|value: f64| {
        WRITTEN.fetch_add(1, Ordering::Relaxed);
        value.to_string()
    });
    line_chart(LineChartProps { up_words: value, ..LineChartProps::new("speeds", "Speeds", lines) })
}

fn made_again(last: f64) -> usize {
    let mut ui = Ui::new(WINDOW, chart(last));
    ui.run(0.2);
    let before = WRITTEN.load(Ordering::Relaxed);
    for _ in 0..5 {
        ui.set_root(chart(last));
        ui.run(0.05);
    }
    WRITTEN.load(Ordering::Relaxed) - before
}

#[test]
fn a_chart_with_a_gap_is_left_alone_when_nothing_changed() {
    assert_eq!((made_again(2.0), made_again(f64::NAN)), (0, 0));
}

fn scroller(heard: fn() -> Action<u8>) -> f64 {
    let content: Element<u8> = column().height(1000).width(300).child(text("long"));
    let inner = row().size(300, 200).on_scroll(move |_| heard());
    let mut ui = Ui::new(WINDOW, scroll().key("page").size(300, 200).child(content.child(inner)));
    ui.scroll_by(Point::new(50.0, 100.0), 40.0);
    ui.scroll_offset("page")
}

#[test]
fn a_pair_of_nothings_is_nothing() {
    let one = scroller(|| None::<u8>.into_action());
    let pair = scroller(|| (None::<u8>, None::<u8>).into_action());
    assert_eq!((one, pair), (40.0, 40.0));
}

#[test]
fn a_pressed_cell_can_be_scrolled_to() {
    let cells = |row: usize, _: usize| text(row.to_string());
    let sheet = grid(Tracks::uniform(101, 20.0), Tracks::uniform(1, 300.0), cells)
        .key("sheet")
        .size(300, 200)
        .headings(1)
        .on_cells(|event: &CellEvent| event.row);
    let mut ui = Ui::new(WINDOW, sheet);
    let pressed = ui.click(Point::new(50.0, 190.0)).messages[0];
    let before = ui.scroll_offset("sheet");
    ui.scroll_to_row("sheet", pressed);
    assert_eq!((pressed, ui.scroll_offset("sheet")), (8, before));
}

fn wide(width: f32) -> Element<()> {
    let cells = Cells::new(|row, _| row.to_string());
    let columns = vec![Column::new("name", width)];
    column().size(300, 200).child(table(TableProps::new("files", columns, 5, cells)))
}

#[test]
fn an_application_can_put_widths_back() {
    let mut ui = Ui::new(WINDOW, wide(200.0));
    ui.drag_mouse(Point::new(197.0, 10.0), Point::new(147.0, 10.0), 5);
    ui.run(0.1);
    let dragged = ui.rect("files-cell-0-name").width;
    ui.set_root(wide(100.0));
    ui.run(0.1);
    assert_eq!((dragged, ui.rect("files-cell-0-name").width), (150.0, 100.0));
}
