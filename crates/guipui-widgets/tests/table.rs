use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Function};
use guipui::element::{Element, column, input, row};
use guipui::event::{Direction, Event, Key, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::paint::display::DrawCommand;
use guipui::platform::MemoryClipboard;
use guipui::text::rich::TextStyle;
use guipui::ui::Ui;
use guipui_widgets::reorder::Moved;
use guipui_widgets::table::{Cell, Cells, Column, Order, Selection, Selects, TableProps, table};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Selected(Selection),
    Picked(Cell),
    Opened(Cell),
    Typed((Cell, String)),
    Sorted((usize, Order)),
    Moved(Moved),
}

const MOUSE: PointerId = PointerId::MOUSE;

/// Rows of 20 under headings, and columns of 100.
fn props(rows: usize) -> TableProps<Msg> {
    let columns = ["name", "size", "date"].map(|title| Column::new(title, 100.0)).to_vec();
    TableProps {
        row_height: 20.0,
        on_select: Callback::new(Msg::Selected),
        ..TableProps::new("files", columns, rows, Cells::new(|row, column| format!("{row}:{column}")))
    }
}

fn page(props: TableProps<Msg>) -> Element<Msg> {
    column().size(300, 200).child(table(props))
}

fn made(props: TableProps<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(300.0, 200.0), page(props))
}

fn drag(ui: &mut Ui<Msg>, from: (f32, f32), to: (f32, f32)) -> Vec<Msg> {
    let (from, to, kind) = (Point::new(from.0, from.1), Point::new(to.0, to.1), PointerKind::Mouse);
    let mut messages = ui.handle(Event::PointerDown { pointer: MOUSE, position: from, kind }).messages;
    messages.extend(ui.handle(Event::PointerMove { pointer: MOUSE, position: to, kind }).messages);
    messages.extend(ui.handle(Event::PointerUp { pointer: MOUSE, position: to }).messages);
    ui.display_list();
    messages.extend(ui.tick(0.02));
    messages
}

fn block(from: (usize, usize), to: (usize, usize)) -> Msg {
    let cell = |(row, column)| Cell::new(row, column);
    Msg::Selected(Selection { from: cell(from), to: cell(to) })
}

#[test]
fn a_block_is_dragged_over_and_copied() {
    let clipboard = MemoryClipboard::default();
    let mut ui = made(TableProps { selects: Selects::Block, ..props(1000) });
    ui.set_platform(clipboard.clone());
    let messages = drag(&mut ui, (110.0, 50.0), (250.0, 90.0));
    assert_eq!(messages, [block((1, 1), (1, 1)), block((1, 1), (3, 2))]);
    ui.press_shortcut(&Shortcut::main(Key::Character('c')));
    assert_eq!(clipboard.contents().as_deref(), Some("1:1\t1:2\n2:1\t2:2\n3:1\t3:2"));
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-3-date"));
    let more = ui.press_shortcut(&Shortcut::new(Key::Down).shift()).messages;
    assert_eq!(more, [block((1, 1), (4, 2))]);
    ui.display_list();
    ui.handle(Event::Modifiers(guipui::event::Modifiers { shift: true, ..Default::default() }));
    assert_eq!(drag(&mut ui, (10.0, 50.0), (10.0, 50.0)), [block((1, 1), (1, 0))]);
}

#[test]
fn keys_go_to_cells_that_are_not_made_yet() {
    let mut ui = made(props(1_000_000));
    ui.click(Point::new(110.0, 30.0));
    ui.display_list();
    ui.tick(0.02);
    assert_eq!(ui.nav(Direction::Down).messages, [block((1, 1), (1, 1))]);
    ui.display_list();
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-1-size"));
    ui.press_shortcut(&Shortcut::main(Key::End));
    ui.display_list();
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-999999-date"));
    assert!(ui.rect("files-cell-999999-date").bottom() <= 200.5);
    assert_eq!(ui.nav(Direction::Down).messages, []);
    assert_eq!(ui.press_shortcut(&Shortcut::new(Key::PageUp)).messages, [block((999_991, 2), (999_991, 2))]);
}

#[test]
fn rows_are_selected_whole_and_the_application_may_say_which() {
    let mut ui = made(TableProps { selects: Selects::Rows, ..props(10) });
    drag(&mut ui, (10.0, 30.0), (10.0, 70.0));
    let selected = |ui: &mut Ui<Msg>| {
        let tree = ui.access_tree();
        tree.iter().filter(|node| node.role == Role::Cell && node.selected == Some(true)).count()
    };
    assert_eq!(selected(&mut ui), 9);
    let told = TableProps { selected: Some(Some(Selection::cell(4, 0))), selects: Selects::Row, ..props(10) };
    let mut ui = made(told);
    assert_eq!(selected(&mut ui), 3);
    drag(&mut ui, (10.0, 30.0), (10.0, 30.0));
    assert_eq!(ui.by_role(Role::Cell, "4:0").selected, Some(true), "it's the application's to change");
}

fn moved(key: &str, from: usize, to: usize) -> Msg {
    Msg::Moved(Moved { key: key.into(), from_list: "files".into(), from, to })
}

#[test]
fn headings_sort_and_move() {
    let all = || TableProps {
        on_sort: Callback::new(Msg::Sorted),
        on_move_column: Callback::new(Msg::Moved),
        sorted: Some((1, Order::Ascending)),
        ..props(10)
    };
    let mut ui = made(all());
    assert_eq!(ui.click(Point::new(20.0, 10.0)).messages, [Msg::Sorted((0, Order::Ascending))]);
    assert_eq!(ui.click(Point::new(120.0, 10.0)).messages, [Msg::Sorted((1, Order::Descending))]);
    assert_eq!(ui.by_role(Role::ColumnHeader, "size").description.as_deref(), Some("Sorted upwards"));
    ui.tick(0.02);
    assert_eq!(ui.press_shortcut(&Shortcut::new(Key::Right).alt()).messages, [moved("size", 1, 2)]);
    for (to, to_place) in [(290.0, Some(2)), (160.0, Some(1)), (110.0, None), (50.0, None)] {
        let mut ui = made(all());
        let messages = drag(&mut ui, (20.0, 10.0), (to, 10.0));
        let dropped: Vec<Msg> = to_place.map(|to| moved("name", 0, to)).into_iter().collect();
        assert_eq!(messages, dropped, "dropped at {to}");
    }
}

#[test]
fn a_cell_shows_what_it_is_given_and_has_the_keys_while_it_is_edited() {
    let field = |editing: Option<Cell>| {
        let cell = Function::with(editing, |editing: &Option<Cell>, at: Cell| {
            (*editing == Some(at)).then(|| input("words").key("field").fill())
        });
        page(TableProps { own_cell: Some(cell), editing, on_open: Callback::new(Msg::Opened), ..props(10) })
    };
    let mut ui = Ui::new(Size::new(300.0, 200.0), field(None));
    ui.click(Point::new(110.0, 50.0));
    let twice = ui.click(Point::new(110.0, 50.0)).messages;
    assert!(twice.contains(&Msg::Opened(Cell::new(1, 1))), "{twice:?}");
    ui.display_list();
    ui.tick(0.02);
    assert_eq!(ui.press_shortcut(&Shortcut::new(Key::Function(2))).messages, [Msg::Opened(Cell::new(1, 1))]);
    ui.set_root(field(Some(Cell::new(1, 1))));
    ui.focus_key("field");
    ui.display_list();
    ui.tick(0.02);
    assert!(ui.rect("field").width >= 96.0, "it has the whole of the cell: {:?}", ui.rect("field"));
    assert!(ui.press_shortcut(&Shortcut::new(Key::Home)).messages.is_empty());
    assert_eq!(ui.focused_key().as_deref(), Some("field"));
}

#[test]
fn the_focus_stays_with_a_row_that_is_sorted_elsewhere() {
    let sorted = |names: [&str; 3]| {
        let names: Arc<[Arc<str>]> = names.map(Arc::from).into();
        let key = Function::with(names, |names: &Arc<[Arc<str>]>, row: usize| names[row].clone());
        page(TableProps { row_key: Some(key), on_pick: Callback::new(Msg::Picked), ..props(3) })
    };
    let mut ui = Ui::new(Size::new(300.0, 200.0), sorted(["one", "two", "three"]));
    ui.click(Point::new(10.0, 30.0));
    ui.display_list();
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-one-name"));
    ui.set_root(sorted(["three", "two", "one"]));
    ui.display_list();
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-one-name"));
    assert_eq!(ui.rect("files-cell-one-name").y, 61.0);
}

#[test]
fn an_empty_table_is_only_headings() {
    let mut ui = made(TableProps { selects: Selects::Block, ..props(0) });
    ui.click(Point::new(110.0, 50.0));
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    assert_eq!(ui.visible_texts(), ["name", "size", "date"]);
}

#[test]
fn a_press_selects_its_row_though_the_application_says_what_is_selected() {
    let made = |selected: Option<Selection>| {
        table(TableProps { selected: Some(selected), selects: Selects::Row, ..props(10) })
    };
    let mut selected = None;
    let mut ui = Ui::new(Size::new(300.0, 300.0), made(selected));
    for place in [0, 4, 2] {
        for message in ui.click_key(&format!("files-cell-{place}-name")).messages {
            if let Msg::Selected(selection) = message {
                selected = Some(selection);
            }
        }
        ui.set_root(made(selected));
        assert_eq!(selected, Some(Selection::cell(place, 0)));
    }
}

#[test]
fn a_button_in_a_cell_only_does_its_own() {
    let button = |cell: Cell| {
        (cell.column == 1).then(|| row().child(row().size(20, 10).key("more").on_press(Msg::Picked(Cell::new(9, 9)))))
    };
    let own = TableProps { own_cell: Some(Function::new(button)), selects: Selects::Row, ..props(1) };
    let mut ui = Ui::new(Size::new(300.0, 300.0), table(own));
    assert_eq!(ui.click_key("more").messages, [Msg::Picked(Cell::new(9, 9))]);
    assert_eq!(ui.click_key("files-cell-0-name").messages, [Msg::Selected(Selection::cell(0, 0))]);
}

#[test]
fn a_row_asked_for_is_one_of_the_tables_own() {
    let mut ui = Ui::new(Size::new(300.0, 200.0), table(props(100)));
    ui.scroll_to_row("files", 50);
    let row = ui.rect("files-cell-50-name");
    assert_eq!(row.bottom(), 199.0, "over the line around it");
    ui.scroll_to_row("files", 0);
    assert_eq!(ui.scroll_offset("files"), 0.0);
}

#[test]
fn it_tells_which_row_the_pointer_is_on_and_leaves_the_space_under_them_alone() {
    let hovered = |row: Option<usize>| Msg::Picked(Cell::new(row.unwrap_or(99), 0));
    let mut ui = Ui::new(Size::new(300.0, 200.0), table(TableProps { on_hover: Callback::new(hovered), ..props(3) }));
    assert_eq!(ui.hover(Point::new(20.0, 30.0)).messages, [hovered(Some(0))]);
    assert_eq!(ui.hover(Point::new(20.0, 50.0)).messages.last(), Some(&hovered(Some(1))));
    assert_eq!(ui.hover(Point::new(20.0, 150.0)).messages, [hovered(None)]);
    assert!(ui.click(Point::new(20.0, 150.0)).messages.is_empty());
}

#[test]
fn a_press_on_the_line_between_two_cells_is_on_one_of_them() {
    let mut ui = made(props(1000));
    let messages = drag(&mut ui, (101.0, 61.0), (101.0, 61.0));
    assert_eq!(messages, [block((2, 1), (2, 1))]);
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-2-size"));
}

#[test]
fn a_cell_is_opened_with_enter_and_typed_in() {
    let mut ui =
        made(TableProps { on_open: Callback::new(Msg::Opened), on_type: Callback::new(Msg::Typed), ..props(10) });
    let at = Cell::new(1, 1);
    ui.click_key("files-cell-1-size");
    assert_eq!(ui.press(Key::Enter).messages, [Msg::Opened(at)]);
    assert_eq!(ui.type_text("7").messages, [Msg::Typed((at, "7".to_owned()))]);
    ui.press(Key::Down);
    assert_eq!(ui.type_text(" ").messages, [Msg::Typed((Cell::new(2, 1), " ".to_owned()))]);

    let mut ui =
        made(TableProps { on_open: Callback::new(Msg::Opened), on_pick: Callback::new(Msg::Picked), ..props(10) });
    ui.click_key("files-cell-1-size");
    assert_eq!(ui.press(Key::Enter).messages, [Msg::Picked(at)]);
}

#[test]
fn only_the_words_of_a_cell_can_look_another_way() {
    let red = Color::srgb(1.0, 0.0, 0.0);
    let style = Function::with(red, |red: &Color, at: Cell| match at.row {
        1 => TextStyle::new().color(*red),
        _ => TextStyle::new(),
    });
    let mut ui = made(TableProps { cell_style: Some(style), ..props(10) });
    let list = ui.display_list();
    let reddened = list.iter().filter_map(|command| match command {
        DrawCommand::Text { content, .. } => {
            let spans = content.spans.as_ref()?;
            spans.iter().any(|span| span.style.color == Some(red)).then(|| content.text.to_string())
        }
        _ => None,
    });
    assert_eq!(reddened.collect::<Vec<String>>(), ["1:0", "1:1", "1:2"]);
}
