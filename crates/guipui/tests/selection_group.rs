use std::sync::atomic::{AtomicUsize, Ordering};

use guipui::component::{Cx, component};
use guipui::element::{Element, column, grid, list, row, scroll, text};
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::platform::{MemoryClipboard, Platform};
use guipui::tracks::Tracks;
use guipui::ui::Ui;

const MOUSE: PointerId = PointerId(0);
const FINGER: PointerId = PointerId(1);

fn line(words: impl Into<String>) -> Element<()> {
    text(words.into()).selectable().height(20).shrink(0)
}

fn said(place: usize) -> Element<()> {
    line(format!("line {place}")).key(format!("line-{place}"))
}

fn made(root: Element<()>) -> Ui<()> {
    Ui::new(Size::new(300.0, 200.0), root)
}

fn down(ui: &mut Ui<()>, x: f32, y: f32) {
    ui.handle(Event::PointerDown { pointer: MOUSE, position: Point::new(x, y), kind: PointerKind::Mouse });
}

fn to(ui: &mut Ui<()>, x: f32, y: f32) {
    ui.handle(Event::PointerMove { pointer: MOUSE, position: Point::new(x, y), kind: PointerKind::Mouse });
}

fn up(ui: &mut Ui<()>, x: f32, y: f32) {
    ui.handle(Event::PointerUp { pointer: MOUSE, position: Point::new(x, y) });
}

fn drag(ui: &mut Ui<()>, from: (f32, f32), end: (f32, f32)) {
    down(ui, from.0, from.1);
    to(ui, end.0, end.1);
    up(ui, end.0, end.1);
}

fn picked(ui: &mut Ui<()>) -> String {
    ui.marked_text().unwrap_or_default()
}

fn lines(from: usize, last: usize) -> String {
    (from..=last).map(|place| format!("line {place}")).collect::<Vec<_>>().join("\n")
}

#[test]
fn texts_are_selected_as_one_and_copied_in_order() {
    let clipboard = MemoryClipboard::default();
    let mut ui = made(column().selection_group().children((0..5).map(said)));
    ui.set_platform(clipboard.clone());
    drag(&mut ui, (0.0, 30.0), (299.0, 70.0));
    assert_eq!(picked(&mut ui), lines(1, 3));
    drag(&mut ui, (299.0, 70.0), (0.0, 30.0));
    assert_eq!(picked(&mut ui), lines(1, 3), "from the end back");
    ui.press_shortcut(&Shortcut::main(Key::Character('c')));
    assert_eq!(clipboard.clone().read_clipboard(), Some(lines(1, 3)));
    let within = ui.rect("line-1");
    drag(&mut ui, (0.0, 30.0), (within.right(), within.y + 30.0));
    assert!(picked(&mut ui).starts_with("line 1\nline"));
    ui.click(Point::new(150.0, 180.0));
    assert_eq!(picked(&mut ui), "");
}

#[test]
fn without_a_group_each_is_its_own() {
    let mut ui = made(column().children((0..5).map(said)));
    drag(&mut ui, (0.0, 30.0), (299.0, 70.0));
    assert_eq!(picked(&mut ui), "line 1");
}

#[test]
fn only_the_selectable_are_in_it_and_what_is_side_by_side_has_a_tab_between() {
    let entry = |place: usize| {
        let number = text(format!("{place}")).width(30);
        let level = line("info").width(60);
        row().height(20).child(number).child(level).child(line(format!("did {place}")).width(100))
    };
    let apart = column().selection_group().child(line("a group in it"));
    let mut ui = made(column().selection_group().children((0..3).map(entry)).child(apart).child(line("end")));
    drag(&mut ui, (31.0, 1.0), (299.0, 199.0));
    assert_eq!(picked(&mut ui), "info\tdid 0\ninfo\tdid 1\ninfo\tdid 2\nend");
}

#[test]
fn a_press_in_a_gap_begins_at_the_nearest() {
    let entry = |place: usize| row().key(format!("row-{place}")).pad_xy(20, 10).child(said(place));
    let mut ui = made(column().selection_group().children((0..4).map(entry)));
    drag(&mut ui, (290.0, 20.0), (290.0, 100.0));
    assert_eq!(picked(&mut ui), format!("\n{}", lines(1, 2)));
    drag(&mut ui, (2.0, 20.0), (290.0, 60.0));
    assert_eq!(picked(&mut ui), lines(0, 1));
}

#[test]
fn a_button_in_a_group_is_still_pressed() {
    let press = row().key("button").height(40).focusable(true).child(text("Press"));
    let mut ui = made(column().selection_group().child(said(0)).child(press));
    ui.click_key("button");
    assert_eq!(ui.focused_key().as_deref(), Some("button"));
    assert_eq!(ui.marked_text(), None);
}

#[test]
fn double_and_triple_presses_go_on_by_words_and_by_texts() {
    let words = ["one two three", "four five six"].map(line);
    let mut ui = made(column().selection_group().children(words));
    let middle = Point::new(45.0, 10.0);
    ui.click(middle);
    ui.click(middle);
    assert_eq!(picked(&mut ui), "two");
    ui.tick(2.0);
    ui.click(middle);
    down(&mut ui, middle.x, middle.y);
    to(&mut ui, 5.0, 30.0);
    up(&mut ui, 5.0, 30.0);
    assert_eq!(picked(&mut ui), "two three\nfour");
    ui.tick(2.0);
    ui.click(middle);
    ui.click(middle);
    down(&mut ui, middle.x, middle.y);
    assert_eq!(picked(&mut ui), "one two three");
    to(&mut ui, 5.0, 30.0);
    up(&mut ui, 5.0, 30.0);
    assert_eq!(picked(&mut ui), "one two three\nfour five six");
}

#[test]
fn shift_and_a_press_extend_it_and_a_shortcut_takes_it_all() {
    let mut ui = made(scroll().selection_group().cull().size(300, 200).children((0..500).map(said)));
    ui.click(Point::new(0.0, 30.0));
    ui.handle(Event::Modifiers(Modifiers { shift: true, ..Modifiers::NONE }));
    ui.click(Point::new(299.0, 70.0));
    ui.handle(Event::Modifiers(Modifiers::NONE));
    assert_eq!(picked(&mut ui), lines(1, 3));
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    assert_eq!(picked(&mut ui), lines(0, 499), "those too far away to be laid out as well");
}

fn long(count: usize) -> Element<()> {
    list(count, 20.0, |place| row().key(format!("row-{place}")).child(said(place))).key("list").size(300, 200)
}

#[test]
fn rows_of_a_list_are_copied_whether_or_not_they_were_built() {
    let mut ui = made(long(100_000).selection_group());
    down(&mut ui, 0.0, 30.0);
    ui.scroll_by(Point::new(10.0, 100.0), 20.0 * 5000.0);
    to(&mut ui, 299.0, 30.0);
    up(&mut ui, 299.0, 30.0);
    let shown = ui.visible_texts();
    assert_eq!(picked(&mut ui), lines(1, 5001));
    assert_eq!(ui.visible_texts(), shown, "what's shown is as it was");
    ui.scroll_by(Point::new(10.0, 100.0), 20.0 * 50_000.0);
    assert_eq!(picked(&mut ui), lines(1, 5001), "with neither end in view");
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    let all = picked(&mut ui);
    assert_eq!(all, lines(0, 99_999));
}

#[test]
fn a_list_can_be_beside_other_things_in_a_group() {
    let page = column().selection_group().child(line("before")).child(long(50).height(100)).child(line("after"));
    let mut ui = made(page);
    drag(&mut ui, (0.0, 5.0), (299.0, 125.0));
    assert_eq!(picked(&mut ui), format!("before\n{}\nafter", lines(0, 49)));
}

static RUNNING: AtomicUsize = AtomicUsize::new(0);

fn alive(cx: &mut Cx, place: &usize) -> Element<()> {
    cx.effect("alive", (), |effect| {
        RUNNING.fetch_add(1, Ordering::Relaxed);
        effect.cleanup(|| {
            RUNNING.fetch_sub(1, Ordering::Relaxed);
        });
    });
    let shown = cx.state("shown", || 0);
    row().child(line(format!("line {place}"))).child(text(format!("{}", shown.get())))
}

#[test]
fn rows_built_to_be_copied_leave_nothing_running() {
    let rows = list(1000, 20.0, |place| component(alive, place)).size(300, 200);
    let mut ui = made(rows.selection_group());
    // Those built as it's laid out start with the next frame.
    ui.display_list();
    ui.display_list();
    let before = RUNNING.load(Ordering::Relaxed);
    ui.click(Point::new(5.0, 5.0));
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    assert_eq!(picked(&mut ui), lines(0, 999));
    ui.display_list();
    assert!(before > 0);
    assert_eq!(RUNNING.load(Ordering::Relaxed), before);
}

#[test]
fn a_table_is_copied_by_rows_with_tabs() {
    let cells = |row: usize, column: usize| line(format!("{row}:{column}"));
    let table = grid(Tracks::uniform(200, 20.0), Tracks::uniform(30, 50.0), cells).pin(1, 1).size(300, 200);
    let mut ui = made(table.selection_group());
    ui.click(Point::new(5.0, 5.0));
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    let row = |row: usize| (0..30).map(|column| format!("{row}:{column}")).collect::<Vec<_>>().join("\t");
    assert_eq!(picked(&mut ui), (0..200).map(row).collect::<Vec<_>>().join("\n"));
}

#[test]
fn held_past_the_edge_it_scrolls_on() {
    let mut ui = made(long(1000).selection_group());
    down(&mut ui, 0.0, 30.0);
    to(&mut ui, 299.0, 260.0);
    assert!(ui.needs_frame() && ui.animating());
    for _ in 0..60 {
        ui.tick(1.0 / 60.0);
    }
    let offset = ui.scroll_offset("list");
    assert!((700.0..900.0).contains(&offset), "{offset}");
    let last = picked(&mut ui).lines().count();
    assert!((43..56).contains(&last), "{last}");
    up(&mut ui, 299.0, 260.0);
    ui.tick(1.0);
    assert_eq!(ui.scroll_offset("list"), offset);
}

#[test]
fn it_stays_on_the_same_text_as_more_comes() {
    let log = |from: usize| scroll().selection_group().size(300, 200).children((from..50).map(said));
    let mut ui = made(log(10));
    drag(&mut ui, (0.0, 30.0), (299.0, 50.0));
    assert_eq!(picked(&mut ui), lines(11, 12));
    ui.set_root(log(5));
    assert_eq!(picked(&mut ui), lines(11, 12));
    ui.set_root(column());
    assert_eq!(ui.marked_text(), None);
}

#[test]
fn a_finger_holds_a_word_and_drags_its_handles_over_others() {
    let mut ui = made(column().selection_group().children((0..8).map(said)));
    let touch = |ui: &mut Ui<()>, from: Point, held: f32, end: Point| {
        ui.handle(Event::PointerDown { pointer: FINGER, position: from, kind: PointerKind::Touch });
        ui.tick(held);
        ui.handle(Event::PointerMove { pointer: FINGER, position: end, kind: PointerKind::Touch });
        ui.handle(Event::PointerUp { pointer: FINGER, position: end });
    };
    let place = Point::new(5.0, 50.0);
    touch(&mut ui, place, 1.0, place);
    assert_eq!(picked(&mut ui), "line");
    let word = ui.rect("line-2");
    touch(&mut ui, Point::new(0.0, word.y - 5.0), 0.0, Point::new(0.0, 5.0));
    assert_eq!(picked(&mut ui), "line 0\nline 1\nline");
}

#[test]
fn what_is_selected_is_drawn_so() {
    let mut ui = made(column().selection_group().children((0..5).map(said)));
    let plain = ui.display_list().len();
    drag(&mut ui, (0.0, 30.0), (299.0, 70.0));
    assert_eq!(ui.display_list().len(), plain + 3);
}

#[test]
fn a_selection_stays_in_the_column_it_began_in() {
    let side = |words: String, column: usize| row().width(100).selection_column(column).child(line(words));
    let entry = move |place: usize| {
        row().height(20).child(side(format!("old {place}"), 0)).child(side(format!("new {place}"), 1))
    };
    let mut ui = made(list(1000, 20, entry).key("list").selection_group());
    for (from, end, name) in [((1.0, 30.0), (250.0, 75.0), "old"), ((101.0, 30.0), (10.0, 75.0), "new")] {
        down(&mut ui, from.0, from.1);
        to(&mut ui, end.0, end.1);
        up(&mut ui, end.0, end.1);
        let words = picked(&mut ui);
        assert!(
            !words.contains('\t') && words.lines().all(|line| name.starts_with(&line[..3.min(line.len())])),
            "{words}"
        );
        assert!(words.starts_with(&format!("{name} 1\n{name} 2")), "{words}");
    }
    ui.press_shortcut(&Shortcut::main(Key::Character('a')));
    assert_eq!(picked(&mut ui), (0..1000).map(|place| format!("new {place}")).collect::<Vec<_>>().join("\n"));
}
