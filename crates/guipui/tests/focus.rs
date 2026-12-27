use guipui::element::{Element, column, grid, input, list, row, scroll, text};
use guipui::event::{Direction, Event};
use guipui::geometry::{Point, Size};
use guipui::style::Length;
use guipui::tracks::Tracks;
use guipui::ui::{Options, Ui};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pick(&'static str),
    Row(usize),
    Done,
}

fn button(key: &'static str) -> Element<Msg> {
    text(key).key(key).on_press(Msg::Pick(key)).size(100.0, 40.0)
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

#[test]
fn the_first_nav_focuses_the_first_button() {
    let mut ui = ui(column().child(text("title")).child(button("a")).child(button("b")));
    assert_eq!(ui.focused_key(), None);
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("a"));
}

#[test]
fn nav_moves_spatially_through_a_grid() {
    let mut ui = ui(column()
        .gap(10.0)
        .child(row().gap(10.0).child(button("a")).child(button("b")))
        .child(row().gap(10.0).child(button("c")).child(button("d"))));
    ui.nav(Direction::Down);
    let steps = [
        (Direction::Right, "b"),
        (Direction::Down, "d"),
        (Direction::Left, "c"),
        (Direction::Up, "a"),
        (Direction::Up, "a"),
        (Direction::Left, "a"),
    ];
    for (direction, expected) in steps {
        ui.nav(direction);
        assert_eq!(ui.focused_key().as_deref(), Some(expected), "after {direction:?}");
    }
}

#[test]
fn activate_sends_the_focused_message() {
    let mut ui = ui(column().child(button("a")).child(button("b")));
    assert!(!ui.activate().consumed, "nothing focused");
    ui.nav(Direction::Down);
    ui.nav(Direction::Down);
    assert_eq!(ui.activate().messages, vec![Msg::Pick("b")]);
}

fn rows(count: usize) -> impl Iterator<Item = Element<Msg>> {
    (0..count).map(|index| text(format!("row {index}")).key(format!("row{index}")).on_press(Msg::Row(index)))
}

#[test]
fn focus_scrolls_itself_into_view() {
    let mut ui = ui(column()
        .child(scroll().key("scroll").expand(1.0).children(rows(40)))
        .child(text("Done").key("done").on_press(Msg::Done)));
    ui.nav(Direction::Down);
    for _ in 0..20 {
        ui.nav(Direction::Down);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("row20"));
    let row = ui.find("row20").unwrap();
    assert_eq!(row.visible_rect(), row.rect, "fully in view");
    assert!(ui.scroll_offset("scroll") > 0.0);
}

#[test]
fn nav_reaches_the_end_of_a_scroll_before_leaving_it() {
    let mut ui = ui(column()
        .child(scroll().key("scroll").expand(1.0).children(rows(40)))
        .child(text("Done").key("done").on_press(Msg::Done)));
    ui.nav(Direction::Down);
    for _ in 0..39 {
        ui.nav(Direction::Down);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("row39"));
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("done"));
    ui.nav(Direction::Up);
    assert_eq!(ui.focused_key().as_deref(), Some("row39"), "back onto the row in view, not one hidden behind");
}

#[test]
fn a_focusable_region_of_plain_rows_is_read_by_scrolling_before_focus_moves_on() {
    let lines = (0..40).map(|index| text(format!("line {index}")).height(30.0));
    let mut ui = ui(column()
        .size(400, 300)
        .child(button("above"))
        .child(scroll().key("story").focusable(true).expand(1.0).children(lines))
        .child(button("below")));
    ui.nav(Direction::Down);
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("story"));
    let mut presses = 0;
    while ui.focused_key().as_deref() == Some("story") {
        ui.nav(Direction::Down);
        presses += 1;
        assert!(presses < 100, "the region is left once it's read to its end");
    }
    assert!(presses > 2, "it scrolled on the way");
    assert_eq!(ui.focused_key().as_deref(), Some("below"));
    assert!(ui.scroll_offset("story") > 500.0, "all the way down");
    ui.nav(Direction::Up);
    ui.nav(Direction::Up);
    assert_eq!(ui.focused_key().as_deref(), Some("story"), "going back up reads it back before leaving");
}

#[test]
fn nav_walks_a_virtual_list_past_its_viewport() {
    let mut ui = ui(column().child(
        list(10_000, 30.0, |index| text(format!("row {index}")).key(format!("row{index}")).on_press(Msg::Row(index)))
            .key("list")
            .height(Length::Px(150.0)),
    ));
    ui.nav(Direction::Down);
    for _ in 0..100 {
        ui.nav(Direction::Down);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("row100"));
    assert_eq!(ui.activate().messages, vec![Msg::Row(100)]);
    for _ in 0..30 {
        ui.nav(Direction::Up);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("row70"));
    let row = ui.find("row70").unwrap();
    assert_eq!(row.visible_rect(), row.rect);
}

fn long_list() -> Ui<usize> {
    let rows = (0..100).map(|index| column().key(format!("row{index}")).height(30).on_press(index));
    Ui::new(Size::new(300.0, 200.0), column().size(300, 200).child(scroll().key("rows").expand(1).children(rows)))
}

#[test]
fn a_controller_carries_on_from_whatever_was_last_touched() {
    let mut ui = long_list();
    ui.focus_key("row1");
    ui.scroll_by(Point::new(100.0, 100.0), 1500.0);
    let touched = Point::new(100.0, 100.0);
    let pointer = guipui::event::PointerId(1);
    ui.handle(Event::PointerDown { pointer, position: touched, kind: guipui::event::PointerKind::Touch });
    assert_eq!(ui.handle(Event::PointerUp { pointer, position: touched }).messages, [53]);
    assert_eq!(ui.focused_key().as_deref(), Some("row53"), "the row tapped has focus");
    ui.nav(Direction::Up);
    assert_eq!(ui.focused_key().as_deref(), Some("row52"), "and up goes to the row above it");
}

#[test]
fn a_controller_goes_back_to_focus_scrolled_out_of_sight_and_carries_on_from_it() {
    let mut ui = long_list();
    ui.focus_key("row1");
    ui.scroll_by(Point::new(100.0, 100.0), 1500.0);
    assert!(!ui.find("row1").unwrap().is_visible());
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("row2"), "focus moves on from where it was");
    let row = ui.find("row2").unwrap();
    assert_eq!(row.visible_rect(), row.rect, "and the view comes back to show it");
}

#[test]
fn a_long_list_keeps_making_the_focused_row_so_a_controller_can_go_back_to_it() {
    let rows =
        list(10_000, 30.0, |index| text(format!("row {index}")).key(format!("row{index}")).on_press(Msg::Row(index)));
    let side = button("side");
    let mut ui = ui(row().child(side).child(rows.key("list").width(Length::Px(200.0)).height(Length::Px(150.0))));
    ui.focus_key("row2");
    ui.scroll_by(Point::new(200.0, 75.0), 60_000.0);
    assert!(ui.find("row2000").is_some_and(|row| row.is_visible()), "the list scrolled far away");
    assert_eq!(ui.focused_key().as_deref(), Some("row2"), "and its focused row still has focus");
    assert!(!ui.find("row2").unwrap().is_visible());
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("row3"));
    assert!(ui.find("row3").unwrap().is_visible(), "the view comes back");
    ui.scroll_by(Point::new(200.0, 75.0), 60_000.0);
    assert!(ui.find("row2").is_none(), "a row focus has left is let go of");
    assert_eq!(ui.activate().messages, vec![Msg::Row(3)]);
}

#[test]
fn a_grid_keeps_making_the_focused_cell_however_far_it_scrolls() {
    let cells = grid(Tracks::uniform(500, 40.0), Tracks::uniform(500, 40.0), |down, across| {
        text(format!("{down},{across}")).key(format!("cell-{down}-{across}")).on_press(Msg::Row(down * 1000 + across))
    });
    let mut ui = ui(column().child(button("top")).child(cells.key("cells").size(200.0, 200.0)));
    ui.focus_key("cell-1-1");
    let position = ui.point_on("cells");
    ui.handle(Event::Scroll { position, delta: Point::new(9_000.0, 9_000.0) });
    assert_eq!(ui.focused_key().as_deref(), Some("cell-1-1"));
    assert!(!ui.find("cell-1-1").unwrap().is_visible());
    ui.nav(Direction::Right);
    assert_eq!(ui.focused_key().as_deref(), Some("cell-1-2"));
    assert!(ui.find("cell-1-2").unwrap().is_visible());
}

fn listed(names: &[&'static str]) -> Element<Msg> {
    column().children(names.iter().map(|name| button(name)))
}

#[test]
fn removing_the_focused_item_leaves_a_controller_beside_where_it_was() {
    let mut ui = ui(listed(&["a", "b", "c", "d"]));
    ui.focus_key("c");
    ui.set_root(listed(&["a", "b", "d"]));
    assert_eq!(ui.focused_key(), None, "nothing has focus once its item is gone");
    assert!(ui.activate().messages.is_empty(), "so nothing is pressed by mistake");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("d"), "the item that moved into its place");
}

#[test]
fn removing_the_last_item_while_focused_goes_to_the_one_before_it() {
    let mut ui = ui(listed(&["a", "b", "c"]));
    ui.focus_key("c");
    ui.set_root(listed(&["a", "b"]));
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("b"));
}

#[test]
fn a_different_screen_takes_a_controller_to_whatever_is_nearest_the_old_focus() {
    let mut ui = ui(listed(&["a", "b", "c"]));
    ui.focus_key("c");
    ui.set_root(row().child(listed(&["first", "second", "third"])).child(listed(&["fourth", "fifth"])));
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("third"), "not the screen's first item");
}

#[test]
fn a_screen_that_takes_focus_itself_is_not_swayed_by_where_focus_was() {
    let mut ui = ui(listed(&["a", "b", "c"]));
    ui.focus_key("c");
    ui.set_root(listed(&["first", "second", "third"]).focus_scope());
    assert_eq!(ui.focused_key().as_deref(), Some("first"));
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("second"));
}

#[test]
fn a_controller_starts_at_the_first_item_when_nothing_was_ever_focused() {
    let mut ui = ui(listed(&["a", "b", "c"]));
    ui.set_root(listed(&["first", "second"]));
    ui.nav(Direction::Up);
    assert_eq!(ui.focused_key().as_deref(), Some("first"));
}

#[test]
fn a_wide_button_touching_the_row_below_is_not_beside_its_first_square() {
    let square = |key: &'static str| text(key).key(key).on_press(Msg::Pick(key)).size(40.0, 40.0);
    let tabs =
        row().gap(8).child(text("buy").key("buy").on_press(Msg::Pick("buy")).size(60.0, 40.0)).child(button("sell"));
    let squares = row().gap(6).child(square("one")).child(square("two")).child(square("three"));
    let mut ui = ui(column().child(tabs).child(squares));
    ui.focus_key("one");
    ui.nav(Direction::Right);
    assert_eq!(ui.focused_key().as_deref(), Some("two"));
    ui.nav(Direction::Right);
    assert_eq!(ui.focused_key().as_deref(), Some("three"));
    ui.nav(Direction::Left);
    ui.nav(Direction::Left);
    assert_eq!(ui.focused_key().as_deref(), Some("one"));
    ui.nav(Direction::Up);
    assert_eq!(ui.focused_key().as_deref(), Some("buy"));
}

#[test]
fn a_ui_can_have_a_controller_carry_on_from_what_is_showing_instead_of_going_back() {
    let mut ui = long_list().with_options(Options { nav_stays_in_view: true, ..Options::default() });
    ui.focus_key("row1");
    ui.scroll_by(Point::new(100.0, 100.0), 1500.0);
    let before = ui.scroll_offset("rows");
    ui.nav(Direction::Down);
    assert!((ui.scroll_offset("rows") - before).abs() < 10.0, "the view stays where the finger left it");
    assert_eq!(ui.focused_key().as_deref(), Some("row50"), "and focus lands on the row showing nearest where it went");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("row51"));
}

#[test]
fn carrying_on_from_what_is_showing_works_in_a_long_list_too() {
    let rows =
        list(10_000, 30.0, |index| text(format!("row {index}")).key(format!("row{index}")).on_press(Msg::Row(index)));
    let page = row().child(button("side")).child(rows.key("list").width(Length::Px(200.0)).height(Length::Px(150.0)));
    let mut ui = ui(page).with_options(Options { nav_stays_in_view: true, ..Options::default() });
    ui.focus_key("row2");
    ui.scroll_by(Point::new(200.0, 75.0), 60_000.0);
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("row2000"), "the first row showing, not the side");
}

fn form(fields: &[&'static str]) -> Element<Msg> {
    let field = |key: &&'static str| input("").key(*key).autofocus().size(100.0, 30.0);
    column().child(button("other")).children(fields.iter().map(field))
}

#[test]
fn autofocus_takes_the_focus_when_it_first_appears() {
    let mut ui = ui(form(&["name"]));
    assert_eq!(ui.focused_key().as_deref(), Some("name"), "as the window opens");
    ui.focus_key("other");
    ui.set_root(form(&["name"]));
    assert_eq!(ui.focused_key().as_deref(), Some("other"), "it doesn't take it again");
    ui.set_root(form(&["name", "email"]));
    assert_eq!(ui.focused_key().as_deref(), Some("email"), "a new one does");
    ui.set_root(form(&[]));
    assert_eq!(ui.focused_key(), None);
    ui.set_root(form(&["name"]));
    assert_eq!(ui.focused_key().as_deref(), Some("name"), "and so does one that comes back");
}

#[test]
fn autofocus_leaves_an_open_dialog_alone() {
    let page = |fields: &[&'static str], open: bool| {
        let dialog = open.then(|| column().key("dialog").focus_scope().child(button("yes")));
        column().child(form(fields)).child(dialog)
    };
    let mut ui = ui(page(&[], true));
    assert_eq!(ui.focused_key().as_deref(), Some("yes"));
    ui.set_root(page(&["name"], true));
    assert_eq!(ui.focused_key().as_deref(), Some("yes"));
}
