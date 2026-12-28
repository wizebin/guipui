use guipui::access::AccessAction;
use guipui::command::Command;
use guipui::element::{Element, column, input, list, row, scroll, stack, text, wrap};
use guipui::event::{Direction, Event, Key, PointerEvent, PointerId, PointerKind, PointerPhase, ScrollEvent, Shortcut};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::canvas::Canvas;
use guipui::paint::display::Scrollbars;
use guipui::style::{Float, Length};
use guipui::ui::{Options, Ui};

const SENTENCE: &str = "a sentence that is long enough to need three lines or so in a row that is this narrow";

fn shown<M: Clone + 'static>(page: Element<M>) -> Ui<M> {
    Ui::new(Size::new(300.0, 200.0), page)
}

#[test]
fn text_is_as_tall_as_the_width_it_ends_up_with_needs() {
    let tall = |words: Element<()>| {
        shown(column().align(guipui::style::Align::Start).child(row().width(300).child(words.key("words"))))
            .rect("words")
    };
    let filled = tall(text(SENTENCE).width(Length::Fill(1.0)));
    assert_eq!(tall(text(SENTENCE).width(0).expand(1)), filled);
    assert_eq!(tall(text(SENTENCE).expand(1)), filled);
    let squeezed = tall(text(SENTENCE).width(900).shrink(1));
    assert_eq!((squeezed.width, squeezed.height), (filled.width, filled.height));
}

#[test]
fn padding_moves_words_and_what_selects_them() {
    let mut ui: Ui<()> = shown(column().child(text("one two").selectable().padding((40.0, 10.0)).key("words")));
    let (drawn, line) = {
        let commands = format!("{:?}", ui.display_list());
        (commands.contains("Rect { x: 40.0, y: 10.0"), ui.rect("words"))
    };
    assert!(drawn);
    assert_eq!(line.height, 20.0 + 20.0);
    let at = Point::new(41.0, 12.0);
    ui.click(at);
    ui.click(at);
    assert_eq!(ui.marked_text().as_deref(), Some("one"));
}

#[test]
fn a_clear_cover_lets_the_wheel_through_and_a_seen_one_does_not() {
    let page = |cover: Option<Element<u32>>| {
        let rows = list(100, 20, |place| text(format!("{place}")).on_press(place as u32)).key("rows").fill();
        stack().fill().child(rows).child(cover)
    };
    let scrolled = |cover: Option<Element<u32>>| {
        let mut ui = shown(page(cover));
        ui.scroll_by(Point::new(100.0, 100.0), 50.0);
        ui.scroll_offset("rows")
    };
    let button = || column().size(50, 20).on_press(7u32);
    assert_eq!(scrolled(None), 50.0);
    assert_eq!(scrolled(Some(column().fill().child(button()))), 50.0);
    assert_eq!(scrolled(Some(column().fill().background(guipui::paint::Color::WHITE))), 0.0);
    assert_eq!(scrolled(Some(column().fill().on_press(1u32))), 0.0);
}

#[test]
fn what_uses_the_arrows_has_them_before_a_command() {
    let steers =
        row().key("steers").focusable(true).size(20, 20).on_nav(|way| (way == Direction::Right).then_some("steered"));
    let command = |name: &str, key: Key| Command::simple(name, "", "command").shortcut(key);
    let page = column().command(command("on", Key::Right)).command(command("back", Key::Left)).child(steers);
    let mut ui = shown(page);
    assert_eq!(ui.press(Key::Right).messages, ["command"]);
    ui.focus_key("steers");
    assert_eq!(ui.press(Key::Right).messages, ["steered"]);
    assert_eq!(ui.press(Key::Left).messages, ["command"], "it has no use for this one");
}

#[test]
fn a_press_in_a_test_does_what_a_window_does() {
    let page = column()
        .command(Command::simple("play", "", "played".to_owned()).shortcut(Key::Space))
        .child(input("ab").key("field").on_change(|words: &str| words.to_owned()))
        .child(row().key("button").size(20, 20).on_press("pressed".to_owned()));
    let mut ui = shown(page);
    ui.focus_key("field");
    assert_eq!(ui.press(Key::Space).messages, ["ab "]);
    ui.focus_key("button");
    assert_eq!(ui.press(Key::Enter).messages, ["pressed"]);
    assert_eq!(ui.press(Key::Space).messages, ["played"]);
}

#[test]
fn a_menu_outside_the_window_is_not_kept_back_by_a_dialog() {
    let dialog = column().focus_scope().child(row().size(20, 20).on_press("ok"));
    let mut ui = shown(column().command(Command::simple("quit", "Quit", "quit")).child(dialog));
    assert!(ui.choose_command("quit").messages.is_empty());
    assert_eq!(ui.choose_command_apart("quit").messages, ["quit"]);
}

#[test]
fn a_wrap_shares_out_what_is_left_of_each_line() {
    let part = |key: &str, wide: f32| column::<()>().key(key).size(wide, 20);
    let page = wrap()
        .width(300)
        .gap(10)
        .child(part("one", 50.0).expand(1))
        .child(part("two", 100.0))
        .child(part("three", 200.0));
    let mut ui = shown(column().child(page));
    assert_eq!(ui.rect("one"), Rect::new(0.0, 0.0, 190.0, 20.0));
    assert_eq!(ui.rect("two"), Rect::new(200.0, 0.0, 100.0, 20.0));
    assert_eq!(ui.rect("three"), Rect::new(0.0, 30.0, 200.0, 20.0));
}

#[test]
fn a_scrolled_page_still_goes_from_its_text() {
    let page: Element<()> = scroll().key("page").size(300, 200).child(text(SENTENCE.repeat(20)).shrink(0));
    let mut ui = shown(page);
    ui.scroll_by(Point::new(5.0, 5.0), 30.0);
    assert_eq!(ui.scroll_offset("page"), 30.0);
}

/// Clear, empty and over everything, as notices are while there are none.
fn cover() -> Element<&'static str> {
    column().key("cover").float(Float::screen())
}

#[test]
fn an_empty_cover_takes_no_presses_from_what_is_under_it() {
    let at = Point::new(50.0, 50.0);
    let context = || stack().fill().child(stack().fill().on_context(|_| "menu"));
    assert_eq!(shown(context().child(cover())).handle(Event::Secondary { position: at }).messages, ["menu"]);
    let popup = || {
        column()
            .key("popup")
            .size(200, 100)
            .on_dismiss("closed")
            .child(column().key("yes").size(60, 30).on_press("yes"))
    };
    let mut ui = shown(stack().fill().child(popup()).child(cover()));
    assert_eq!(ui.click_key("yes").messages, ["yes"]);
    assert_eq!(ui.click(Point::new(150.0, 80.0)).messages, [""; 0], "a clear part of it is still in it");
    assert_eq!(ui.click(Point::new(250.0, 150.0)).messages, ["closed"]);
}

#[test]
fn an_empty_cover_leaves_the_scrollbar_to_be_dragged() {
    let rows = list(100, 20, |place| text(format!("{place}"))).key("rows").fill();
    let mut ui = shown(stack().fill().child(rows).child(cover()));
    ui.set_scrollbars(Some(Scrollbars::default()));
    ui.drag_mouse(Point::new(297.0, 5.0), Point::new(297.0, 100.0), 4);
    assert!(ui.scroll_offset("rows") > 500.0, "{}", ui.scroll_offset("rows"));
}

#[test]
fn what_is_asked_for_in_an_update_is_done_to_what_it_leads_to() {
    let field = |value: &str| input(value).key("field").width(100);
    let rows = |count: usize| list(count, 20, |place| text(format!("{place}"))).key("rows").fill();
    let mut ui: Ui<()> = shown(column().fill().child(rows(20)));
    assert!(!ui.focus_key("field"));
    ui.set_root(column().fill().child(field("")).child(rows(20)));
    assert_eq!(ui.focused_key().as_deref(), Some("field"));

    ui.select("field", 0..3);
    ui.set_root(column().fill().child(field("words")).child(rows(20)));
    assert_eq!(ui.selection().as_deref(), Some("wor"));

    assert!(!ui.scroll_to_row("rows", 500));
    ui.set_root(rows(1000));
    assert!(ui.visible_texts().iter().any(|words| words == "500"));
    ui.scroll_to("rows", 15000.0);
    ui.set_root(rows(1001));
    assert_eq!(ui.scroll_offset("rows"), 15000.0);
    ui.scroll_to_end("rows");
    ui.set_root(rows(1100));
    assert!(ui.visible_texts().iter().any(|words| words == "1099"));
}

#[test]
fn what_was_asked_for_is_not_done_again_later() {
    let rows = |count: usize| list(count, 20, |place| text(format!("{place}"))).key("rows").fill();
    let mut ui: Ui<()> = shown(rows(100));
    ui.scroll_to("rows", 400.0);
    ui.scroll_by(Point::new(50.0, 50.0), 100.0);
    ui.set_root(rows(101));
    assert_eq!(ui.scroll_offset("rows"), 500.0);
    ui.scroll_to("rows", 0.0);
    ui.display_list();
    ui.set_root(rows(102));
    assert_eq!(ui.scroll_offset("rows"), 0.0);
}

#[test]
fn a_scroll_that_is_not_wanted_goes_on_to_scroll() {
    let sideways = |event: &ScrollEvent| (event.delta.x != 0.0).then_some("sideways");
    let rows = || list(100, 20, |place| text(format!("{place}"))).key("rows").fill();
    let wheel =
        |across: f32, down: f32| Event::Scroll { position: Point::new(50.0, 50.0), delta: Point::new(across, down) };
    for mut ui in [shown(rows().on_scroll(sideways)), shown(column().fill().on_scroll(sideways).child(rows()))] {
        assert_eq!(ui.handle(wheel(0.0, 40.0)).messages, [""; 0]);
        assert_eq!(ui.scroll_offset("rows"), 40.0);
        assert_eq!(ui.handle(wheel(40.0, 0.0)).messages, ["sideways"]);
    }
    let mut ui = shown(column().fill().on_scroll(|_| "around").child(rows()));
    assert_eq!(ui.handle(wheel(0.0, -40.0)).messages, [""; 0], "at its end it still has the wheel");
}

#[test]
fn what_a_list_is_in_hears_a_mouse_on_its_rows() {
    let rows = list(100, 20, |place| text(format!("{place}"))).key("rows").fill();
    let mut ui = shown(column().fill().on_pointer(|event: &PointerEvent| event.clicks).child(rows));
    assert_eq!(ui.click(Point::new(50.0, 50.0)).messages, [1, 1]);
}

#[test]
fn files_over_are_told_of_where_nothing_takes_them() {
    let over = |position| Event::FilesOver { position };
    let mut ui = shown(stack().fill().on_files_over(|over| over).child(column().fill()));
    let response = ui.handle(over(Some(Point::new(50.0, 50.0))));
    assert_eq!((response.messages, response.consumed), (vec![true], false));
    assert_eq!(ui.handle(Event::FilesLeft).messages, [false]);
    assert_eq!(ui.handle(over(None)).messages, [true]);
}

#[test]
fn commands_on_what_floats_around_a_dialog_are_the_dialogs() {
    let undo = |message: &'static str, name: &'static str| {
        Command::simple(name, "Undoes.", message).shortcut(Shortcut::main(Key::Character('z')))
    };
    let window = column().size(100, 80).focus_scope().child(column().key("yes").size(50, 20).on_press("yes"));
    let dialog = scroll().float(Float::screen()).child(column().child(window)).command(undo("dialog", "undo_here"));
    let mut ui = shown(stack().fill().command(undo("page", "undo")).child(dialog));
    let able = |ui: &mut Ui<&'static str>, name: &str| {
        ui.commands().iter().any(|info| &*info.name == name && info.unavailable.is_none())
    };
    assert!(able(&mut ui, "undo_here"));
    assert!(!able(&mut ui, "undo"), "the page is behind it");
    assert_eq!(ui.press_shortcut(&Shortcut::main(Key::Character('z'))).messages, ["dialog"]);
}

#[test]
fn what_is_selected_outside_a_field_is_the_selection() {
    let mut ui: Ui<()> = shown(column().fill().child(text("Leave it by the door").selectable()));
    ui.drag_mouse(Point::new(1.0, 8.0), Point::new(60.0, 8.0), 5);
    assert!(ui.marked_text().is_some_and(|words| !words.is_empty()));
    assert_eq!(ui.selection(), ui.marked_text());
    assert_eq!(ui.selections().first().cloned(), ui.marked_text());
}

#[test]
fn what_is_placed_in_a_stack_is_no_larger_than_what_is_in_it() {
    let tip = || column().key("tip").absolute().margin(20).child(column().size(24, 10));
    for around in [stack().fill().pad(5), column().fill().pad(5), row().fill().pad(5)] {
        let mut ui: Ui<()> = shown(around.child(tip()));
        assert_eq!(ui.rect("tip"), Rect::new(20.0, 20.0, 24.0, 10.0));
    }
}

#[test]
fn letting_go_of_a_control_is_told_once_however_it_was_changed() {
    let control = column()
        .key("control")
        .size(100, 20)
        .focusable(true)
        .value(0.5)
        .on_pointer(|event: &PointerEvent| (event.phase != PointerPhase::Up).then_some("moved"))
        .on_nav(|direction| (direction == Direction::Right).then_some("nudged"))
        .on_set_value(|_: f32| "set");
    let mut ui = shown(column().fill().on_let_go("let go").child(control));
    let (from, to) = (Point::new(10.0, 10.0), Point::new(250.0, 150.0));
    let pointer = PointerId::default();
    let kind = PointerKind::Mouse;
    let mut told = ui.handle(Event::PointerDown { pointer, position: from, kind }).messages;
    told.extend(ui.handle(Event::PointerMove { pointer, position: to, kind }).messages);
    assert_eq!(told, ["moved", "moved"]);
    assert_eq!(ui.handle(Event::PointerUp { pointer, position: to }).messages, ["let go"]);
    ui.handle(Event::PointerDown { pointer, position: from, kind });
    assert_eq!(ui.handle(Event::PointerCancel { pointer }).messages, ["let go"]);
    assert!(ui.focus_key("control"));
    assert_eq!(ui.press(Key::Right).messages, ["nudged", "let go"]);
    assert_eq!(ui.press(Key::Left).messages, [""; 0]);
    let id = ui.layout().find("control").unwrap().id;
    assert_eq!(ui.perform(id, &AccessAction::SetValue(0.7)).unwrap().messages, ["set", "let go"]);
}

#[test]
fn a_wheel_that_turns_in_notches_is_told_from_fingers() {
    let mut ui = shown(column().fill().on_scroll(|event: &ScrollEvent| event.notched));
    let (position, delta) = (Point::new(50.0, 50.0), Point::new(0.0, 40.0));
    assert_eq!(ui.handle(Event::Notch { position, delta }).messages, [true]);
    assert_eq!(ui.handle(Event::Scroll { position, delta }).messages, [false]);
}

#[test]
fn a_test_can_put_the_pointer_on_something() {
    let mut ui = shown(column().child(column().key("row").size(50, 20).on_hover(|over| over)));
    assert_eq!(ui.hover_key("row").messages, [true]);
}

#[test]
fn a_canvas_is_only_the_same_as_itself() {
    let (one, other) = (Canvas::new(2, 2), Canvas::new(2, 2));
    assert_eq!(one, one.clone());
    assert_ne!(one, other);
}

#[test]
fn what_is_held_at_an_edge_scrolls_faster_the_longer_it_is_held() {
    let rows = || list(100_000, 20, |place| text(format!("{place}")).drag_item(format!("{place}"))).key("rows").fill();
    let held = |options: Options, seconds: f32| {
        let mut ui: Ui<()> = shown(rows()).with_options(options);
        let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
        ui.handle(Event::PointerDown { pointer, position: Point::new(20.0, 50.0), kind });
        ui.handle(Event::PointerMove { pointer, position: Point::new(20.0, 190.0), kind });
        ui.run(seconds);
        ui.scroll_offset("rows")
    };
    let (soon, later) = (held(Options::default(), 1.0), held(Options::default(), 5.0));
    assert!((100.0..400.0).contains(&soon), "{soon}");
    assert!(later > 6000.0, "{later}");
    let slow = held(Options { fastest_pull: Some(100), ..Options::default() }, 5.0);
    assert!((450.0..510.0).contains(&slow), "{slow}");
}
