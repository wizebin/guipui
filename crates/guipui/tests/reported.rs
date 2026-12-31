use guipui::access::AccessAction;
use guipui::command::Command;
use guipui::component::{Action, Cx, component, focus_key};
use guipui::element::{Element, column, grid, input, list, row, scroll, stack, text, wrap};
use guipui::event::{
    CellEvent, Direction, Event, ItemOver, Key, PointerButton, PointerEvent, PointerId, PointerKind, PointerPhase,
    ScrollEvent, Shortcut,
};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::canvas::Canvas;
use guipui::paint::display::Scrollbars;
use guipui::paint::image::{Pixmap, Textures};
use guipui::paint::{Color, Transform};
use guipui::style::{Float, Length};
use guipui::text::fonts::Fonts;
use guipui::tracks::Tracks;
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
    let mut ui = shown(stack().fill().on_files_over(|over| over.is_some()).child(column().fill()));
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
fn a_drag_that_is_taken_away_says_so() {
    let ended = |event: &PointerEvent| match (event.phase, event.cancelled) {
        (PointerPhase::Up, true) => Some("taken"),
        (PointerPhase::Up, false) => Some("let go"),
        (_, cancelled) => cancelled.then_some("wrong"),
    };
    let mut ui: Ui<&str> = shown(column().size(100, 100).on_pointer(ended).on_button(PointerButton::Secondary, ended));
    let (position, pointer, kind) = (Point::new(10.0, 10.0), PointerId(3), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position, kind });
    assert_eq!(ui.handle(Event::PointerUp { pointer, position }).messages, ["let go"]);
    ui.handle(Event::PointerDown { pointer, position, kind });
    assert_eq!(ui.handle(Event::PointerCancel { pointer }).messages, ["taken"]);
    let button = PointerButton::Secondary;
    ui.handle(Event::Button { button, down: true, position, kind: PointerKind::Mouse });
    assert_eq!(ui.handle(Event::LetGo).messages, ["taken"], "the window lost the focus");
}

#[test]
fn a_press_on_cells_that_is_taken_away_says_so() {
    let ended = |event: &CellEvent| (event.phase, event.cancelled);
    let rows = list(5, 20, |place| text(format!("{place}"))).fill().on_cells(ended);
    let mut ui: Ui<(PointerPhase, bool)> = shown(rows);
    let (position, pointer, kind) = (Point::new(10.0, 10.0), PointerId(3), PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position, kind });
    assert_eq!(ui.handle(Event::PointerCancel { pointer }).messages, [(PointerPhase::Up, true)]);
    ui.handle(Event::PointerDown { pointer, position, kind });
    assert_eq!(ui.handle(Event::PointerUp { pointer, position }).messages, [(PointerPhase::Up, false)]);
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

#[test]
fn an_outline_past_a_clip_is_only_not_drawn() {
    let past = || row().outline(2, Color::WHITE).size(60, 20).absolute();
    for margin in [Insets { left: 105.0, ..Insets::ZERO }, Insets { top: 105.0, ..Insets::ZERO }] {
        let page = stack().fill().child(stack().size(100, 100).clip().child(past().margin(margin)));
        let picture = Ui::<()>::new(Size::new(300.0, 200.0), page).render(1.0, &Fonts::new(), &Textures::new());
        assert!(picture.data.iter().all(|byte| *byte == 0));
    }
}

#[test]
fn what_is_put_on_a_component_is_told_with_its_own() {
    fn board(cx: &mut Cx, _: &()) -> Element<&'static str> {
        let width = cx.state("width", || 0.0);
        let set = width.setter();
        let own = |event: &ScrollEvent| (event.delta.y < 0.0).then_some("own");
        column()
            .fill()
            .on_layout(move |area: Rect| set.set(area.width))
            .on_scroll(own)
            .child(text(width.get().to_string()))
    }
    let around = |event: &ScrollEvent| (event.delta.y > 0.0).then_some("around");
    let page = component(board, ()).on_layout(|_| "laid").on_scroll(around);
    let mut ui = Ui::new(Size::new(300.0, 200.0), page);
    assert_eq!(ui.arrivals(), ["laid"]);
    assert_eq!(ui.visible_texts(), ["300"]);
    assert_eq!(ui.scroll_by(Point::new(20.0, 20.0), 30.0).messages, ["around"]);
    assert_eq!(ui.scroll_by(Point::new(20.0, 20.0), -30.0).messages, ["own"]);
}

#[test]
fn a_focus_set_after_one_asked_for_stays() {
    let page = || column().children(["one", "two"].map(|key| row::<()>().size(20, 20).focusable(true).key(key)));
    let mut ui = Ui::new(Size::new(300.0, 200.0), page());
    ui.focus_key("one");
    let before = ui.focused();
    ui.focus_key("two");
    ui.set_focus(before);
    ui.set_root(page());
    assert_eq!(ui.focused_key().as_deref(), Some("one"));
}

#[test]
fn the_edge_of_the_window_takes_hold_of_the_scrollbar() {
    let cells = grid(Tracks::uniform(1000, 20.0), Tracks::uniform(2, 50.0), |_, _| row::<()>()).key("grid").fill();
    let mut ui = Ui::new(Size::new(300.0, 200.0), cells);
    ui.set_scrollbars(Some(Scrollbars::default()));
    ui.drag_mouse(Point::new(299.5, 10.0), Point::new(299.5, 199.0), 5);
    assert_eq!(ui.scroll_offset("grid"), 19_800.0);
}

#[test]
fn each_thing_that_scrolls_gathers_speed_of_its_own() {
    let went = |wait: f32| {
        let region = |key: &str| {
            let rows = (0..200).map(|_| column::<()>().height(40).shrink(0).drag_item("card"));
            scroll().key(key).size(200, 300).children(rows)
        };
        let mut ui = Ui::new(Size::new(400.0, 300.0), row().child(region("one")).child(region("other")));
        let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
        ui.handle(Event::PointerDown { pointer, position: Point::new(50.0, 100.0), kind });
        ui.handle(Event::PointerMove { pointer, position: Point::new(50.0, 130.0), kind });
        ui.handle(Event::PointerMove { pointer, position: Point::new(50.0, 297.0), kind });
        ui.run(wait);
        ui.handle(Event::PointerMove { pointer, position: Point::new(300.0, 297.0), kind });
        ui.run(1.0);
        ui.scroll_offset("other")
    };
    let (fresh, after) = (went(0.0), went(2.0));
    assert!((fresh - after).abs() < 20.0, "{fresh} and {after}");
}

#[test]
fn an_item_left_alone_goes_to_what_is_around() {
    let knows = |over: &ItemOver| (&*over.item == "own").then_some("inside");
    let inside = column()
        .size(100, 100)
        .on_item_over(|over: Option<&ItemOver>| over.filter(|over| &*over.item == "own").map(|_| "over inside"))
        .on_item_drop(knows);
    let around = column()
        .on_item_over(|over: Option<&ItemOver>| over.map(|_| "over around"))
        .on_item_drop(|_: &ItemOver| "around")
        .child(inside);
    let page = row()
        .child(column().size(40, 40).drag_item("own"))
        .child(column().size(40, 40).drag_item("other"))
        .child(around);
    let mut ui = Ui::new(Size::new(300.0, 300.0), page);
    let over = Point::new(130.0, 50.0);
    let told = ui.drag_mouse(Point::new(60.0, 20.0), over, 2).messages;
    assert_eq!((told.contains(&"over around"), told.last()), (true, Some(&"around")));
    let told = ui.drag_mouse(Point::new(20.0, 20.0), over, 2).messages;
    assert_eq!((told.contains(&"over inside"), told.last()), (true, Some(&"inside")));
}

#[test]
fn letters_are_as_sharp_when_zoomed_once_they_rest() {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    let words = || text::<(), _>("Brightness, contrast").color(Color::WHITE).absolute();
    let shown = |zoom: f32, at: Point| {
        let transform =
            Transform { scale: Point::new(zoom, zoom), translate: at, origin: Point::ZERO, ..Transform::default() };
        stack().fill().child(words().font_size(13).transform(transform))
    };
    let sharpness = |picture: Pixmap| {
        let apart = |pair: &[u8]| (f64::from(pair[0]) - f64::from(pair[4])).powi(2);
        picture.data.windows(5).step_by(4).map(apart).sum::<f64>().sqrt()
    };
    let made = |page: Element<()>| Ui::new(Size::new(600.0, 100.0), page).with_measure(fonts.clone());
    for zoom in [0.9, 1.0, 1.5, 2.7] {
        let plain = stack().fill().child(words().font_size(13.0 * zoom));
        let plain = sharpness(made(plain).render(1.5, &fonts, &Textures::new()));
        let mut ui = made(shown(zoom * 1.1, Point::ZERO));
        ui.render(1.5, &fonts, &Textures::new());
        ui.set_root(shown(zoom, Point::new(0.3, 0.3)));
        let moving = sharpness(ui.render(1.5, &fonts, &Textures::new()));
        ui.tick(0.05);
        assert!(ui.needs_frame(), "it's drawn again as it rests");
        ui.run(0.3);
        assert!(!ui.needs_frame());
        let rested = sharpness(ui.render(1.5, &fonts, &Textures::new()));
        assert!(rested > plain * 0.93, "at {zoom}: {rested} and not {plain}, {moving} as it moved");
    }
}

#[test]
fn a_field_hears_the_focus_leave_before_what_was_pressed_acts() {
    let page = |press: Action<&'static str>| {
        let field = input("").key("field").size(100, 20).on_change(|_: &str| "typed");
        let field = field.on_focus(|has| if has { "came" } else { "left" });
        column().child(field).child(column().key("button").size(100, 20).on_press(press))
    };
    let mut ui = shown(page(Action::Send("saved")));
    let id = |ui: &mut Ui<&'static str>| ui.layout().find("button").unwrap().id;
    assert_eq!(ui.click_key("field").messages, ["came"]);
    assert_eq!(ui.click_key("button").messages, ["left", "saved"]);
    ui.click_key("field");
    let button = id(&mut ui);
    assert_eq!(ui.perform(button, &AccessAction::Activate).unwrap().messages, ["left", "saved"]);

    let mut ui = shown(page(Action::Batch(vec![Action::Send("bold"), focus_key("field")])));
    ui.click_key("field");
    assert_eq!(ui.click_key("button").messages, ["bold"], "it's only passing through");
}
