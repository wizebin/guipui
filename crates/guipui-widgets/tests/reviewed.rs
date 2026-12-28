use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, Function, component, focus_key};
use guipui::element::{Element, column, input, row, text};
use guipui::event::{Direction, Event, Key, Modifiers, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Rect, Size};
use guipui::platform::MemoryClipboard;
use guipui::ui::Ui;
use guipui_widgets::date_picker::{DatePickerProps, date_picker};
use guipui_widgets::dates::Date;
use guipui_widgets::line_chart::{Line, LineChartProps, line_chart, round_steps, short};
use guipui_widgets::plane::{PlaneProps, plane};
use guipui_widgets::reorder::{Moved, ReorderProps, reorder};
use guipui_widgets::table::{Cell, Cells, Column, Selection, Selects, TableProps, table};
use guipui_widgets::tree::{Branch, BranchMoved, TreeProps, tree};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Selected(Selection),
    Resized((usize, f32)),
    Picked(Vec<usize>),
    Moved(BranchMoved),
    Put(Moved),
    Date(Date),
}

const SIZE: Size = Size::new(400.0, 400.0);
const ALL: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

fn boxed(child: Element<Msg>) -> Element<Msg> {
    column().size(400, 400).child(child)
}
fn made(child: Element<Msg>) -> Ui<Msg> {
    let mut ui = Ui::new(SIZE, boxed(child));
    settle(&mut ui);
    ui
}
fn settle(ui: &mut Ui<Msg>) {
    ui.display_list();
    ui.tick(0.02);
    ui.display_list();
}
/// Rows of 20 under headings, columns of 100, and no `row_key`.
fn plain(names: &[&str], selects: Selects) -> TableProps<Msg> {
    let names: Arc<[Arc<str>]> = names.iter().map(|name| Arc::from(*name)).collect();
    let columns = ["name", "size", "date"].map(|title| Column::new(title, 100.0)).to_vec();
    let count = names.len();
    let cells = Cells::of(names, |names: &Arc<[Arc<str>]>, row, column| format!("{}{column}", names[row]));
    TableProps {
        row_height: 20.0,
        selects,
        on_select: Callback::new(Msg::Selected),
        ..TableProps::new("files", columns, count, cells)
    }
}
fn keyed(names: &[&str], selects: Selects) -> TableProps<Msg> {
    let keys: Arc<[Arc<str>]> = names.iter().map(|name| Arc::from(*name)).collect();
    let key = Function::with(keys, |keys: &Arc<[Arc<str>]>, row: usize| keys[row].clone());
    TableProps { row_key: Some(key), ..plain(names, selects) }
}
fn copy(ui: &mut Ui<Msg>) {
    ui.press_shortcut(&Shortcut::main(Key::Character('c')));
}

#[test]
fn copying_all_once_there_are_fewer_rows() {
    let clipboard = MemoryClipboard::default();
    let mut ui = made(table(plain(&ALL, Selects::Block)));
    ui.set_platform(clipboard.clone());
    ui.click(Point::new(10.0, 30.0));
    settle(&mut ui);
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    settle(&mut ui);
    ui.set_root(boxed(table(plain(&ALL[..2], Selects::Block))));
    settle(&mut ui);
    copy(&mut ui);
    assert_eq!(clipboard.contents().as_deref(), Some("a0\ta1\ta2\nb0\tb1\tb2"));
}
#[test]
fn copying_with_shift_from_a_row_that_is_gone() {
    let mut ui = made(table(plain(&ALL, Selects::Rows)));
    ui.set_platform(MemoryClipboard::default());
    ui.click(Point::new(10.0, 130.0));
    settle(&mut ui);
    ui.set_root(boxed(table(plain(&ALL[..3], Selects::Rows))));
    settle(&mut ui);
    ui.handle(Event::Modifiers(Modifiers { shift: true, ..Default::default() }));
    ui.click(Point::new(10.0, 30.0));
    settle(&mut ui);
    copy(&mut ui);
}
#[test]
fn what_is_selected_goes_with_its_row_as_the_focus_does() {
    let mut ui = made(table(keyed(&ALL, Selects::Row)));
    ui.click(Point::new(10.0, 30.0));
    settle(&mut ui);
    ui.set_root(boxed(table(keyed(&["f", "e", "a", "d", "c", "b"], Selects::Row))));
    settle(&mut ui);
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-a-name"));
    ui.nav(Direction::Down);
    settle(&mut ui);
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-d-name"), "the one under a");
}
#[test]
fn the_selected_row_after_sorting() {
    let mut ui = made(table(keyed(&ALL, Selects::Row)));
    ui.click(Point::new(10.0, 30.0));
    settle(&mut ui);
    ui.set_root(boxed(table(keyed(&["f", "e", "a", "d", "c", "b"], Selects::Row))));
    settle(&mut ui);
    assert_eq!(ui.by_role(Role::Cell, "a0").selected, Some(true));
}

fn list(keys: &[&str]) -> Element<Msg> {
    let keys: Vec<Arc<str>> = keys.iter().map(|key| Arc::from(*key)).collect();
    let line = Function::with(keys.clone(), |keys: &Vec<Arc<str>>, place: usize| {
        row().height(30).child(text(keys[place].to_string()))
    });
    boxed(reorder(ReorderProps::new("l", keys, line, Callback::new(Msg::Put))))
}
/// Drags `a` under `c`, as another row comes before them all.
fn dragged(before: Element<Msg>, after: Element<Msg>, held: &str, onto: &str) -> Vec<Msg> {
    let mut ui = Ui::new(SIZE, before);
    let (from, pointer, kind) = (ui.rect(held).center(), PointerId::MOUSE, PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position: from, kind });
    ui.handle(Event::PointerMove { pointer, position: Point::new(from.x, from.y + 40.0), kind });
    ui.set_root(after);
    settle(&mut ui);
    let to = ui.rect(onto);
    let to = Point::new(to.x + 50.0, to.bottom() - 2.0);
    ui.handle(Event::PointerMove { pointer, position: to, kind });
    ui.handle(Event::PointerUp { pointer, position: to }).messages
}
#[test]
fn a_dragged_row_is_the_one_that_moves() {
    let after = ["new", "a", "b", "c"];
    let told = dragged(list(&after[1..]), list(&after), "l-a", "l-c");
    let [Msg::Put(moved)] = &told[..] else { panic!("{told:?}") };
    let mut items = after.to_vec();
    moved.apply(&mut items);
    assert_eq!(items, ["new", "b", "c", "a"], "{moved:?}");
}
fn leaves(name: &str, labels: &[&str]) -> Element<Msg> {
    let branches = Arc::new(labels.iter().map(|label| Branch::leaf(*label)).collect());
    let props = TreeProps::new(name, branches, Callback::new(Msg::Picked));
    tree(TreeProps { on_move: Callback::new(Msg::Moved), ..props })
}
#[test]
fn a_dragged_branch_is_the_one_that_moves() {
    let after = ["new", "a", "b", "c"];
    let told = dragged(boxed(leaves("t", &after[1..])), boxed(leaves("t", &after)), "t-a", "t-c");
    let [Msg::Moved(moved)] = &told[..] else { panic!("{told:?}") };
    assert_eq!(moved.from, [1]);
}
#[test]
fn a_branch_of_another_tree_is_left_alone() {
    let half = |child: Element<Msg>| column().width(150).child(child);
    let both = row().child(half(leaves("files", &ALL))).child(half(leaves("files-2", &["x", "y", "z"])));
    let mut ui = made(both);
    let (from, to) = (ui.rect("files-2-x").center(), ui.rect("files-b").center());
    assert_eq!(ui.drag_mouse(from, to, 5).messages, []);
}
fn chart(points: Vec<(f64, f64)>) -> LineChartProps {
    LineChartProps::new("load", "Load", vec![Line::new("One", points)])
}
#[test]
fn a_chart_that_goes_on_under_the_pointer() {
    let page = |from: u32| {
        let points = (from..from + 10).map(|at| (f64::from(at), 5.0)).collect();
        boxed(line_chart(chart(points)))
    };
    let mut ui = Ui::new(SIZE, page(0));
    settle(&mut ui);
    let plot = ui.rect("load");
    ui.hover(Point::new(plot.x + 5.0, plot.center().y));
    ui.set_root(page(20));
    settle(&mut ui);
    assert_ne!(ui.by_role(Role::Chart, "Load").value_text.as_deref(), Some("0: "), "20 to 29 are shown");
}
#[test]
fn two_lines_of_one_name_as_a_table() {
    let line = |value: f64| Line::new("Load", vec![(0.0, value), (1.0, value)]);
    let props = LineChartProps { as_table: true, ..LineChartProps::new("load", "Load", vec![line(1.0), line(2.0)]) };
    let mut ui = made(line_chart(props));
    let second = ui.by_role(Role::Cell, "2").rect.center();
    ui.click(second);
    settle(&mut ui);
    let tree = ui.access_tree();
    assert_eq!(tree.iter().find(|node| node.focused).map(|node| node.name.to_string()).as_deref(), Some("2"));
}
fn picker(earliest: u32, latest: u32) -> Element<Msg> {
    let day = |day: u32| Date::new(2027, 3, day).unwrap();
    let props = DatePickerProps::new("d", "Day", None, day(9), Callback::new(Msg::Date));
    boxed(date_picker(DatePickerProps { earliest: Some(day(earliest)), latest: Some(day(latest)), ..props }))
}
#[test]
fn a_day_is_not_picked_where_none_can_be() {
    let mut ui = Ui::new(SIZE, picker(20, 5));
    ui.click_key("d");
    assert_eq!(ui.activate().messages, []);
}
#[test]
fn a_day_is_not_picked_once_the_limits_move() {
    let mut ui = Ui::new(SIZE, picker(5, 20));
    ui.click_key("d");
    ui.set_root(picker(15, 20));
    settle(&mut ui);
    assert_eq!(ui.activate().messages, []);
}
#[test]
fn marks_differ() {
    for reach in [(0.0, 0.002), (0.0, 1_150_000.0), (100_000.0, 100_050.0)] {
        let names: Vec<String> = round_steps(reach, 4.8).into_iter().map(short).collect();
        let mut once = names.clone();
        once.dedup();
        assert_eq!(names, once);
    }
}
#[test]
fn a_quarter_of_a_million() {
    assert_eq!(short(1_250_000.0), "1.25M");
}
#[test]
fn a_plane_zoomed_to_nothing() {
    let areas = Arc::from([Rect::new(0.0, 0.0, 10.0, 10.0)]);
    let props = PlaneProps::new("board", areas, Function::new(|_: usize| text("thing")));
    let mut ui = made(plane(PlaneProps { zooms: (0.0, 4.0), ..props }));
    for _ in 0..60 {
        ui.handle(Event::Pinch { position: Point::new(200.0, 200.0), by: 0.01 });
        settle(&mut ui);
    }
}
#[test]
fn steps_between_very_small_numbers() {
    assert!(round_steps((0.0, 2.0e-323), 4.0).len() < 100);
}
#[test]
fn names_that_look_numbered() {
    let holds = |name: &str, leaf: &str| Branch::holding(name, vec![Branch::leaf(leaf)]);
    let branches = Arc::new(vec![holds("a", "x"), holds("a", "y"), holds("a (2)", "z")]);
    let props = TreeProps::new("t", branches, Callback::new(Msg::Picked));
    let mut ui = made(tree(TreeProps { starts_open: vec![vec![1]], ..props }));
    assert_eq!(ui.visible_texts(), ["a", "a", "y", "a (2)"]);
}
#[test]
fn a_row_is_not_lit_once_the_pointer_has_gone() {
    let mut ui = made(column().size(400, 200).child(table(plain(&ALL, Selects::Cell))));
    let before = format!("{:?}", ui.display_list());
    ui.hover(Point::new(10.0, 50.0));
    ui.hover(Point::new(10.0, 390.0));
    ui.run(1.0);
    assert!(before == format!("{:?}", ui.display_list()));
}
#[test]
fn a_narrow_column_dragged_narrower() {
    let columns = vec![Column::new("n", 40.0), Column::new("m", 100.0)];
    let on_resize = Callback::new(Msg::Resized);
    let mut ui = made(table(TableProps { columns, on_resize, ..plain(&ALL, Selects::Cell) }));
    let grip = ui.rect("files-grip-0").center();
    let told = ui.drag_mouse(grip, Point::new(grip.x - 5.0, grip.y), 3).messages;
    let [Msg::Resized((0, width))] = told[..] else { panic!("{told:?}") };
    assert!(width <= 40.0, "{width}");
}
fn editor(cx: &mut Cx, _: &()) -> Element<Msg> {
    let editing = cx.state("editing", || None::<Cell>);
    let (set, now) = (editing.setter(), *editing.get());
    let cell = Function::with((now, set), |(now, set), at: Cell| {
        (*now == Some(at)).then(|| {
            input("words")
                .key("field")
                .fill()
                .on_submit((set.set(None), focus_key(plain(&ALL, Selects::Cell).cell_key(at))))
        })
    });
    let on_open = Callback::new(move |at| (set.set(Some(at)), focus_key("field")));
    boxed(table(TableProps { own_cell: Some(cell), editing: now, on_open, ..plain(&ALL, Selects::Cell) }))
}
#[test]
fn the_focus_goes_back_to_a_cell_that_was_edited() {
    let mut ui = Ui::new(SIZE, component(editor, ()));
    ui.click(Point::new(110.0, 70.0));
    settle(&mut ui);
    ui.press(Key::Function(2));
    settle(&mut ui);
    ui.press(Key::Enter);
    settle(&mut ui);
    assert_eq!(ui.focused_key().as_deref(), Some("files-cell-2-size"));
}
