use guipui::command::Command;
use guipui::element::{Element, column, input, list, row, scroll, stack, text, wrap};
use guipui::event::{Direction, Key};
use guipui::geometry::{Point, Rect, Size};
use guipui::style::Length;
use guipui::ui::Ui;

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
