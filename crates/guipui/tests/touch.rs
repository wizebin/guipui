use guipui::element::{Element, column, input, row, scroll, text};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::display::DrawCommand;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Over(usize, bool),
    Moved,
    Pressed,
}

const FINGER: PointerId = PointerId(3);

fn page() -> Ui<Msg> {
    let bar =
        |place: usize| column().key(format!("bar-{place}")).expand(1).on_hover(move |over| Msg::Over(place, over));
    let chart = row().height(100).children((0..4).map(bar));
    let dial = column().key("dial").height(50).on_move(|_| Msg::Moved);
    let button: Element<Msg> = column().key("button").height(50).on_press(Msg::Pressed);
    let page = scroll().key("page").child(chart).child(dial).child(button).child(column().height(900));
    Ui::new(Size::new(400.0, 300.0), page)
}

fn down(ui: &mut Ui<Msg>, x: f32, y: f32) -> Vec<Msg> {
    ui.handle(Event::PointerDown { pointer: FINGER, position: Point::new(x, y), kind: PointerKind::Touch }).messages
}

fn to(ui: &mut Ui<Msg>, x: f32, y: f32) -> Vec<Msg> {
    ui.handle(Event::PointerMove { pointer: FINGER, position: Point::new(x, y), kind: PointerKind::Touch }).messages
}

fn up(ui: &mut Ui<Msg>, x: f32, y: f32) -> Vec<Msg> {
    ui.handle(Event::PointerUp { pointer: FINGER, position: Point::new(x, y) }).messages
}

#[test]
fn a_tap_points_at_what_a_mouse_would() {
    let mut ui = page();
    assert_eq!(down(&mut ui, 50.0, 50.0), [Msg::Over(0, true)]);
    assert_eq!(up(&mut ui, 50.0, 50.0), [], "it's still pointed at once the finger is gone");
    assert_eq!(down(&mut ui, 150.0, 50.0), [Msg::Over(0, false), Msg::Over(1, true)]);
    up(&mut ui, 150.0, 50.0);
    assert_eq!(down(&mut ui, 50.0, 120.0), [Msg::Moved, Msg::Over(1, false)]);
}

#[test]
fn a_finger_moving_across_what_does_not_scroll_looks_along_it() {
    let mut ui = page();
    down(&mut ui, 50.0, 50.0);
    assert_eq!(to(&mut ui, 150.0, 55.0), [Msg::Over(0, false), Msg::Over(1, true)]);
    assert_eq!(to(&mut ui, 250.0, 90.0), [Msg::Over(1, false), Msg::Over(2, true)]);
    assert_eq!(up(&mut ui, 250.0, 90.0), []);
    assert_eq!(ui.scroll_offset("page"), 0.0);
}

#[test]
fn a_finger_moving_the_way_the_page_scrolls_scrolls_it() {
    let mut ui = page();
    down(&mut ui, 50.0, 80.0);
    assert_eq!(to(&mut ui, 52.0, 20.0), [Msg::Over(0, false)]);
    assert_eq!(ui.scroll_offset("page"), 60.0);
}

#[test]
fn holding_still_first_looks_whichever_way_it_moves() {
    let mut ui = page();
    down(&mut ui, 50.0, 90.0);
    (0..40).for_each(|_| drop(ui.tick(1.0 / 60.0)));
    to(&mut ui, 52.0, 20.0);
    assert_eq!(ui.scroll_offset("page"), 0.0);
}

#[test]
fn a_tapped_button_is_not_left_looking_pointed_at() {
    let mut ui = page();
    down(&mut ui, 50.0, 170.0);
    assert_eq!(up(&mut ui, 50.0, 170.0), [Msg::Pressed]);
    assert_eq!(ui.hovered(), None);
}

fn writing() -> Ui<Msg> {
    let page = scroll()
        .key("page")
        .child(input("one two three").key("field").height(40).on_change(|_: &str| Msg::Moved))
        .child(text("four five six").key("label").height(40).selectable())
        .child(column().height(900));
    Ui::new(Size::new(400.0, 300.0), page)
}

fn hold(ui: &mut Ui<Msg>) {
    (0..30).for_each(|_| drop(ui.tick(1.0 / 60.0)));
}

#[test]
fn a_finger_on_a_field_scrolls_or_taps() {
    let mut ui = writing();
    down(&mut ui, 20.0, 20.0);
    assert_eq!(ui.focused(), None, "it may be about to scroll");
    to(&mut ui, 20.0, -20.0);
    up(&mut ui, 20.0, -20.0);
    assert_eq!((ui.scroll_offset("page"), ui.focused()), (40.0, None));
    ui.scroll_by(Point::new(20.0, 100.0), -40.0);
    down(&mut ui, 20.0, 20.0);
    up(&mut ui, 20.0, 20.0);
    assert_eq!(ui.focused_key().as_deref(), Some("field"));
    assert_eq!(ui.selection().as_deref(), Some(""));
}

#[test]
fn holding_picks_a_word_and_offers_the_menu() {
    let mut ui = writing();
    down(&mut ui, 4.0, 20.0);
    hold(&mut ui);
    assert_eq!(ui.selection().as_deref(), Some("one"));
    up(&mut ui, 4.0, 20.0);
    assert!(ui.find("text-menu-Copy").is_some());
    assert_eq!(ui.typing().map(|typing| (typing.anchor, typing.caret)), Some((0, 3)), "it's still being typed in");
}

#[test]
fn text_is_picked_by_holding_and_stretched_by_its_handles() {
    let mut ui = writing();
    let label = ui.rect("label");
    down(&mut ui, 4.0, label.y + 4.0);
    hold(&mut ui);
    up(&mut ui, 4.0, label.y + 4.0);
    assert_eq!(ui.marked_text().as_deref(), Some("four"));
    let knobs: Vec<Point> = ui
        .display_list()
        .into_iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, .. } if rect.width == rect.height && rect.width == 11.0 => Some(rect.center()),
            _ => None,
        })
        .collect();
    let [_, last] = knobs[..] else { panic!("a handle at each end, not {knobs:?}") };
    down(&mut ui, last.x, last.y);
    assert!(ui.find("text-menu-Copy").is_none());
    to(&mut ui, 390.0, label.y + 4.0);
    assert_eq!(ui.marked_text().as_deref(), Some("four five six"));
    up(&mut ui, 390.0, label.y + 4.0);
    assert!(ui.find("text-menu-Copy").is_some());
}

#[test]
fn a_host_can_type_through_a_field_of_its_own() {
    let mut ui = writing();
    let page = |words: &str| input(words).key("field").on_change(|_: &str| Msg::Moved);
    let mut over = |words: &str, start: usize, end: usize, with: &str, caret: usize| {
        ui.set_root(page(words));
        ui.focus_key("field");
        ui.type_over(start, end, with, caret, caret).messages
    };
    assert_eq!(over("one", 3, 3, "é", 5), [Msg::Moved]);
    assert_eq!(over("oneé", 3, 3, "", 0), [], "only the caret moved");
    assert_eq!(over("oneé", 4, 5, "x", 5), [], "never inside a letter");
    assert_eq!(ui.typing().map(|typing| typing.caret), Some(0));
}
