use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Function};
use guipui::element::{Element, column, row, text};
use guipui::event::{Event, Key, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;
use guipui_widgets::reorder::{Heights, Moved, ReorderProps, reorder};

type Lists = [Vec<Arc<str>>; 2];

fn keys(names: &[&str]) -> Vec<Arc<str>> {
    names.iter().map(|name| Arc::from(*name)).collect()
}

fn part(name: &str, items: &[Arc<str>], heights: Heights) -> Element<Moved> {
    let label = |items: &Vec<Arc<str>>, place: usize| {
        row().height(20).focusable(true).key("face").child(text(items[place].to_string()))
    };
    reorder(ReorderProps {
        group: "chores".into(),
        gap: 10.0,
        heights,
        ..ReorderProps::new(name, items, Function::with(items.to_vec(), label), Callback::new(|moved: Moved| moved))
    })
}

fn page(lists: &Lists) -> Element<Moved> {
    row().size(400, 300).children([
        column().width(200).child(part("today", &lists[0], Heights::Fitted)),
        column().width(200).child(part("later", &lists[1], Heights::Fitted)),
    ])
}

fn shown(lists: &Lists) -> Ui<Moved> {
    Ui::new(Size::new(400.0, 300.0), page(lists))
}

fn chores() -> Lists {
    [keys(&["water", "feed", "bake", "read"]), Vec::new()]
}

fn hold(ui: &mut Ui<Moved>, from: Point, to: Point) {
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position: from, kind });
    ui.handle(Event::PointerMove { pointer, position: to, kind });
    ui.tick(0.0);
}

fn drop_at(ui: &mut Ui<Moved>, position: Point) -> Vec<Moved> {
    ui.handle(Event::PointerUp { pointer: PointerId::MOUSE, position }).messages
}

fn moved(key: &str, from: usize, to: usize) -> Moved {
    Moved { key: key.into(), from_list: "today".into(), from, to }
}

#[test]
fn a_row_lands_where_it_is_let_go() {
    // Rows of 20 with 10 between: 0, 30, 60 and 90.
    for (let_go, lands) in
        [(5.0, None), (35.0, None), (45.0, Some(1)), (75.0, Some(2)), (105.0, Some(3)), (250.0, None)]
    {
        let mut ui = shown(&chores());
        hold(&mut ui, Point::new(20.0, 10.0), Point::new(30.0, let_go));
        let messages = drop_at(&mut ui, Point::new(30.0, let_go));
        let expected: Vec<Moved> = lands.map(|to| moved("water", 0, to)).into_iter().collect();
        assert_eq!(messages, expected, "let go at {let_go}");
    }
}

#[test]
fn one_goes_into_an_empty_list_of_the_same_group() {
    let mut lists = chores();
    let mut ui = shown(&lists);
    hold(&mut ui, Point::new(20.0, 40.0), Point::new(250.0, 10.0));
    let messages = drop_at(&mut ui, Point::new(250.0, 10.0));
    assert_eq!(messages, [moved("feed", 1, 0)]);
    let feed = lists[0].remove(1);
    lists[1].insert(0, feed);
    ui.set_root(page(&lists));
    hold(&mut ui, Point::new(20.0, 10.0), Point::new(250.0, 18.0));
    assert_eq!(drop_at(&mut ui, Point::new(250.0, 18.0)), [moved("water", 0, 1)]);
}

#[test]
fn keys_move_it_and_the_focus_goes_with_it() {
    let [mut items, _] = chores();
    let mut ui = shown(&[items.clone(), Vec::new()]);
    ui.click(Point::new(20.0, 10.0));
    let alt = |key: Key| Shortcut::new(key).alt();
    for (key, expected) in [(Key::Down, moved("water", 0, 1)), (Key::End, moved("water", 1, 3))] {
        let messages = ui.press_shortcut(&alt(key)).messages;
        assert_eq!(messages, std::slice::from_ref(&expected));
        expected.apply(&mut items);
        ui.set_root(page(&[items.clone(), Vec::new()]));
        ui.tick(0.0);
    }
    assert!(ui.press_shortcut(&alt(Key::Down)).messages.is_empty(), "it's the last");
    assert_eq!(ui.press_shortcut(&alt(Key::Up)).messages, [moved("water", 3, 2)]);
    assert_eq!(ui.by_role(Role::ListItem, "water").position, Some((4, 4)));
}

#[test]
fn a_long_list_only_makes_what_is_in_view_and_follows_what_moves() {
    let mut items: Vec<Arc<str>> = (0..5000).map(|place| Arc::from(format!("row {place}"))).collect();
    let page = |items: &[Arc<str>]| column().size(400, 300).child(part("today", items, Heights::Each(20.0)));
    let mut ui: Ui<Moved> = Ui::new(Size::new(400.0, 300.0), page(&items));
    ui.click(Point::new(20.0, 10.0));
    for _ in 0..40 {
        let messages = ui.press_shortcut(&Shortcut::new(Key::Down).alt()).messages;
        assert_eq!(messages.len(), 1);
        messages[0].apply(&mut items);
        ui.set_root(page(&items));
        ui.tick(0.0);
    }
    assert_eq!(&*items[40], "row 0");
    assert!(ui.visible_texts().iter().any(|text| text == "row 0"), "{:?}", ui.visible_texts());
    let messages = ui.press_shortcut(&Shortcut::new(Key::End).alt()).messages;
    messages[0].apply(&mut items);
    ui.set_root(page(&items));
    ui.tick(0.0);
    assert!(ui.visible_texts().iter().any(|text| text == "row 0"), "{:?}", ui.visible_texts());
    assert_eq!(ui.press_shortcut(&Shortcut::new(Key::Up).alt()).messages, [moved("row 0", 4999, 4998)]);
}
