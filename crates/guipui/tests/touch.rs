use guipui::element::{Element, column, input, row, scroll, text};
use guipui::event::{Event, Key, PointerId, PointerKind, Shortcut};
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
    assert_eq!(ui.selection().as_deref(), Some(""), "it may be about to move");
    to(&mut ui, 6.0, 21.0);
    up(&mut ui, 6.0, 21.0);
    assert!(ui.find("text-menu-Copy").is_some());
    assert_eq!(ui.typing().map(|typing| (typing.anchor, typing.caret)), Some((0, 3)), "it's still being typed in");
}

#[test]
fn a_finger_held_in_a_field_carries_the_caret_with_it() {
    let field = input("evolved").key("field").width(300).height(40);
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 200.0), field.on_change(|_: &str| None::<Msg>));
    let caret = |ui: &mut Ui<Msg>| ui.typing().map(|typing| (typing.anchor, typing.caret)).unwrap();
    down(&mut ui, 200.0, 20.0);
    hold(&mut ui);
    assert_eq!(caret(&mut ui), (7, 7));
    let mut seen: Vec<usize> = (0..=20)
        .rev()
        .map(|part| {
            to(&mut ui, part as f32 * 5.0, 20.0);
            let (anchor, caret) = caret(&mut ui);
            assert_eq!(anchor, caret, "nothing is picked on the way");
            caret
        })
        .collect();
    seen.dedup();
    assert_eq!(seen, [7, 6, 5, 4, 3, 2, 1, 0]);
    up(&mut ui, 0.0, 20.0);
    assert_eq!(caret(&mut ui), (0, 0));
    assert!(ui.find("text-menu-Paste").is_none(), "it was only put somewhere");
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

fn with_menus() -> Ui<&'static str> {
    let item = |key: &'static str| column().key(key).height(40).on_press(|| "pressed");
    let page = scroll()
        .key("page")
        .child(item("plain").on_context(|_| || "menu"))
        .child(item("dragged").on_context(|_| || "menu").drag_item("it"))
        .child(item("without"))
        .child(column().height(900));
    Ui::new(Size::new(400.0, 300.0), page)
}

fn held<M: Clone + 'static>(ui: &mut Ui<M>, y: f32) -> Vec<M> {
    let position = Point::new(20.0, y);
    ui.handle(Event::PointerDown { pointer: FINGER, position, kind: PointerKind::Touch });
    (0..30).flat_map(|_| ui.tick(1.0 / 60.0)).collect()
}

fn lifted<M: Clone + 'static>(ui: &mut Ui<M>, y: f32) -> Vec<M> {
    ui.handle(Event::PointerUp { pointer: FINGER, position: Point::new(20.0, y) }).messages
}

#[test]
fn a_finger_held_still_opens_a_menu_in_place_of_a_press() {
    let mut ui = with_menus();
    assert_eq!(held(&mut ui, 20.0), ["menu"]);
    assert!(lifted(&mut ui, 20.0).is_empty());
    assert_eq!(ui.click(Point::new(20.0, 20.0)).messages, ["pressed"]);
}

#[test]
fn what_is_also_dragged_opens_its_menu_as_the_finger_lifts() {
    let mut ui = with_menus();
    assert!(held(&mut ui, 60.0).is_empty());
    assert_eq!(lifted(&mut ui, 60.0), ["menu"]);
    held(&mut ui, 60.0);
    ui.handle(Event::PointerMove { pointer: FINGER, position: Point::new(20.0, 90.0), kind: PointerKind::Touch });
    assert_eq!(ui.dragged_item(), Some("it"));
    assert!(lifted(&mut ui, 90.0).is_empty());
}

#[test]
fn holding_what_has_no_menu_presses_and_a_finger_that_moves_scrolls() {
    let mut ui = with_menus();
    assert!(held(&mut ui, 100.0).is_empty());
    assert_eq!(lifted(&mut ui, 100.0), ["pressed"]);
    let position = Point::new(20.0, 20.0);
    ui.handle(Event::PointerDown { pointer: FINGER, position, kind: PointerKind::Touch });
    ui.handle(Event::PointerMove { pointer: FINGER, position: Point::new(20.0, -10.0), kind: PointerKind::Touch });
    assert!((0..30).flat_map(|_| ui.tick(1.0 / 60.0)).collect::<Vec<_>>().is_empty());
    assert_eq!(ui.scroll_offset("page"), 30.0);
}

#[test]
fn shift_and_f10_open_the_menu_of_what_has_the_focus() {
    let mut ui = with_menus();
    ui.focus_key("plain");
    assert_eq!(ui.press_shortcut(&Shortcut::new(Key::Function(10)).shift()).messages, ["menu"]);
}

#[test]
fn a_finger_past_the_words_picks_the_last_one() {
    let mut ui: Ui<Msg> = Ui::new(
        Size::new(400.0, 200.0),
        input("one two ").key("field").width(300).height(40).on_change(|_: &str| None::<Msg>),
    );
    down(&mut ui, 280.0, 20.0);
    hold(&mut ui);
    up(&mut ui, 280.0, 20.0);
    assert_eq!(ui.typing().map(|typing| (typing.anchor, typing.caret)), Some((4, 7)));
}

#[test]
fn the_menu_leaves_what_a_finger_picked_in_sight() {
    for room_above in [0.0, 200.0] {
        let field = input("one two three").key("field").width(300).height(40);
        let page = column().child(column().height(room_above)).child(field.on_change(|_: &str| None::<Msg>));
        let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 400.0), page);
        down(&mut ui, 4.0, room_above + 20.0);
        hold(&mut ui);
        up(&mut ui, 4.0, room_above + 20.0);
        let (menu, field) = (ui.rect("text-menu-Copy"), ui.rect("field"));
        assert!(if room_above > 0.0 { menu.bottom() < field.y + 12.0 } else { menu.y > field.y + 28.0 }, "{menu:?}");
        assert!(ui.find("text-menu-Redo").is_none(), "there's nothing to redo");
        let knobs = ui
            .display_list()
            .into_iter()
            .filter(|command| matches!(command, DrawCommand::Rect { rect, .. } if rect.width == 11.0));
        assert_eq!(knobs.count(), 2);
    }
}

#[test]
fn the_menu_follows_what_is_picked_as_the_keyboard_opens() {
    let field = input("one two three").key("field").width(300).height(40);
    let page = column().fill().child(column().expand(1)).child(field.on_change(|_: &str| None::<Msg>));
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 600.0), page);
    down(&mut ui, 4.0, 580.0);
    hold(&mut ui);
    up(&mut ui, 4.0, 580.0);
    ui.run(0.1);
    ui.set_keyboard(250.0);
    ui.run(0.1);
    let (menu, field) = (ui.rect("text-menu-Copy"), ui.rect("field"));
    assert!(field.bottom() <= 350.0 && menu.bottom() < field.y + 12.0 && menu.y > field.y - 80.0, "{menu:?} {field:?}");
}

fn slid(ui: &mut Ui<Msg>, x: f32, y: f32) -> usize {
    ui.slide_caret(Some(Point::new(x, y)));
    let typing = ui.typing().unwrap();
    assert_eq!(typing.anchor, typing.caret);
    typing.caret
}

#[test]
fn a_caret_slid_from_the_keyboard_stays_in_its_only_line() {
    let field = input("evolved").key("field").width(300).height(40).on_change(|_: &str| None::<Msg>);
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 200.0), field);
    ui.focus_key("field");
    ui.type_over(3, 3, "", 3, 3);
    assert_eq!(slid(&mut ui, 0.0, 80.0), 3, "there's nothing below");
    assert_eq!(slid(&mut ui, 0.0, -200.0), 3, "or above");
    assert_eq!(slid(&mut ui, -500.0, 0.0), 0);
    assert!(slid(&mut ui, 12.0, 0.0) > 0, "it comes back as soon as the finger does");
    assert_eq!(slid(&mut ui, 500.0, 0.0), 7);
}

#[test]
fn a_caret_slid_from_the_keyboard_goes_through_the_lines_as_theyre_drawn() {
    let words = "one two three four five six seven eight";
    let field = input(words).multiline().key("field").on_change(|_: &str| None::<Msg>);
    let mut ui: Ui<Msg> = Ui::new(Size::new(90.0, 300.0), field);
    ui.focus_key("field");
    ui.type_over(0, 0, "", 2, 2);
    let second = slid(&mut ui, 0.0, 20.0);
    assert!(second > 2 && second < words.len(), "{second}");
    assert!(slid(&mut ui, 0.0, 20.0) > second);
    assert!(slid(&mut ui, 0.0, 900.0) < words.len(), "it's still no further along");
    ui.slide_caret(None);
    assert_eq!(slid(&mut ui, 0.0, -900.0), 2);
}
