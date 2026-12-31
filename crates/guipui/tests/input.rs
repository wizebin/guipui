use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, text};
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::display::DrawCommand;
use guipui::platform::{Cursor, MemoryClipboard};
use guipui::text::FIXED_ADVANCE;
use guipui::text::commands::TextCommand;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Sent(String),
}

const LETTER: f32 = 16.0 * FIXED_ADVANCE;

fn field(cx: &mut Cx, starts_as: &&'static str) -> Element<Msg> {
    let value = cx.state("value", || starts_as.to_string());
    let keep = value.setter();
    let held = value.get().clone();
    column().child(
        input(held.clone())
            .key("field")
            .width(200)
            .placeholder("Name")
            .on_change(move |text| keep.set(text.to_owned()))
            .on_submit(Msg::Sent(held)),
    )
}

fn ui(starts_as: &'static str) -> Ui<Msg> {
    let mut ui = Ui::new(Size::new(400.0, 300.0), component(field, starts_as));
    ui.focus_key("field");
    ui
}

fn value(ui: &mut Ui<Msg>) -> String {
    ui.find("field").and_then(|node| node.text()).unwrap_or_default().to_owned()
}

fn hold(ui: &mut Ui<Msg>, modifiers: Modifiers) {
    ui.handle(Event::Modifiers(modifiers));
}

const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
const CONTROL: Modifiers = Modifiers { control: true, ..Modifiers::NONE };

#[test]
fn typing_goes_in_at_the_caret() {
    let mut ui = ui("");
    ui.type_text("embo");
    assert_eq!(value(&mut ui), "embo");
    ui.press(Key::Left);
    ui.press(Key::Left);
    ui.type_text("X");
    assert_eq!(value(&mut ui), "emXbo");
    ui.press(Key::Home);
    ui.type_text("<");
    ui.press(Key::End);
    ui.type_text(">");
    assert_eq!(value(&mut ui), "<emXbo>");
}

#[test]
fn backspace_and_delete_take_one_character_or_the_selection() {
    let mut ui = ui("pebblin");
    ui.press(Key::Backspace);
    assert_eq!(value(&mut ui), "pebbli");
    ui.press(Key::Home);
    ui.press(Key::Delete);
    assert_eq!(value(&mut ui), "ebbli");
    hold(&mut ui, SHIFT);
    ui.press(Key::Right);
    ui.press(Key::Right);
    assert_eq!(ui.selection().as_deref(), Some("eb"));
    hold(&mut ui, Modifiers::NONE);
    ui.press(Key::Backspace);
    assert_eq!(value(&mut ui), "bli");
}

#[test]
fn a_whole_character_goes_at_once_however_many_bytes_it_is() {
    let mut ui = ui("né👍🏽");
    ui.press(Key::Backspace);
    assert_eq!(value(&mut ui), "né");
    ui.press(Key::Backspace);
    assert_eq!(value(&mut ui), "n");
}

#[test]
fn the_caret_moves_by_words_with_control_held() {
    let mut ui = ui("wild hexling appears");
    hold(&mut ui, CONTROL);
    ui.press(Key::Left);
    hold(&mut ui, Modifiers { shift: true, ..CONTROL });
    ui.press(Key::Left);
    assert_eq!(ui.selection().as_deref(), Some("hexling "));
    hold(&mut ui, CONTROL);
    ui.press(Key::Backspace);
    assert_eq!(value(&mut ui), "wild appears");
}

#[test]
fn typing_replaces_what_is_selected() {
    let mut ui = ui("bitwisp");
    hold(&mut ui, CONTROL);
    ui.run_text_command(TextCommand::SelectAll);
    hold(&mut ui, Modifiers::NONE);
    assert_eq!(ui.selection().as_deref(), Some("bitwisp"));
    ui.type_text("embo");
    assert_eq!(value(&mut ui), "embo");
    assert_eq!(ui.selection().as_deref(), Some(""));
}

#[test]
fn an_arrow_lets_go_of_the_selection_at_its_end() {
    let mut ui = ui("abcdef");
    ui.press(Key::Left);
    hold(&mut ui, SHIFT);
    ui.press(Key::Left);
    ui.press(Key::Left);
    hold(&mut ui, Modifiers::NONE);
    assert_eq!(ui.selection().as_deref(), Some("de"));
    ui.press(Key::Left);
    ui.type_text("-");
    assert_eq!(value(&mut ui), "abc-def");
}

#[test]
fn cut_copy_and_paste_go_through_the_clipboard() {
    let clipboard = MemoryClipboard::default();
    let mut ui = ui("embo");
    ui.set_platform(clipboard.clone());
    hold(&mut ui, CONTROL);
    ui.run_text_command(TextCommand::SelectAll);
    ui.press(Key::Character('c'));
    assert_eq!(clipboard.contents().as_deref(), Some("embo"));
    ui.press(Key::Character('x'));
    assert_eq!(value(&mut ui), "");
    ui.press(Key::Character('v'));
    ui.press(Key::Character('v'));
    assert_eq!(value(&mut ui), "emboembo");
}

#[test]
fn enter_submits_and_other_keys_are_left_for_others() {
    let mut ui = ui("embo");
    assert_eq!(ui.press(Key::Enter).messages, [Msg::Sent("embo".to_owned())]);
    assert!(!ui.press(Key::Escape).consumed);
    assert!(!ui.handle(Event::Key(Key::Up)).consumed);
    assert!(ui.press(Key::Left).consumed);
}

#[test]
fn a_press_puts_the_caret_under_the_pointer_and_a_drag_selects() {
    let mut ui = ui("abcdefgh");
    ui.set_focus(None);
    let left = ui.rect("field").x;
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let position = Point::new(left + LETTER * 2.7, 8.0);
    ui.handle(Event::PointerDown { pointer, position, kind });
    assert_eq!(ui.focused_key().as_deref(), Some("field"), "pressing an input focuses it");
    ui.handle(Event::PointerMove { pointer, position: Point::new(left + LETTER * 5.1, 8.0), kind });
    ui.handle(Event::PointerUp { pointer, position: Point::new(left + LETTER * 5.1, 8.0) });
    assert_eq!(ui.selection().as_deref(), Some("de"));
    ui.type_text("-");
    assert_eq!(value(&mut ui), "abc-fgh");
}

#[test]
fn a_double_click_selects_the_word_and_a_triple_everything() {
    let mut ui = ui("wild hexling appears");
    let position = Point::new(ui.rect("field").x + LETTER * 7.0, 8.0);
    ui.click(position);
    ui.click(position);
    assert_eq!(ui.selection().as_deref(), Some("hexling"));
    ui.click(position);
    assert_eq!(ui.selection().as_deref(), Some("wild hexling appears"));
    ui.run(1.0);
    ui.click(position);
    assert_eq!(ui.selection().as_deref(), Some(""));
}

fn texts(ui: &mut Ui<Msg>) -> Vec<(String, f32)> {
    let commands = ui.display_list();
    let texts = commands.iter().filter_map(|command| match command {
        DrawCommand::Text { content, rect, .. } => Some((content.text.to_string(), rect.x)),
        _ => None,
    });
    texts.collect()
}

#[test]
fn an_empty_input_shows_its_placeholder_and_a_password_shows_dots() {
    let mut ui = ui("");
    assert_eq!(texts(&mut ui), [("Name".to_owned(), 0.0)]);
    let secret = column().child(input("hunter2").key("field").width(200).password());
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), secret);
    assert_eq!(texts(&mut ui), [("•••••••".to_owned(), 0.0)]);
    let clipboard = MemoryClipboard::default();
    ui.set_platform(clipboard.clone());
    ui.focus_key("field");
    hold_any(&mut ui, CONTROL);
    ui.run_text_command(TextCommand::SelectAll);
    ui.press(Key::Character('c'));
    assert_eq!(clipboard.contents(), None);
}

fn hold_any<M: Clone + 'static>(ui: &mut Ui<M>, modifiers: Modifiers) {
    ui.handle(Event::Modifiers(modifiers));
}

#[test]
fn text_longer_than_the_input_scrolls_to_keep_the_caret_in_view() {
    let mut ui = ui("");
    ui.type_text(&"m".repeat(40));
    let [(_, x)] = texts(&mut ui)[..] else { panic!("one line of text") };
    // Forty letters are 320 wide in a box of 200, so the text starts well off to the left.
    assert!(x < -100.0, "the text is scrolled, starting at {x}");
    ui.press(Key::Home);
    let [(_, x)] = texts(&mut ui)[..] else { panic!("one line of text") };
    assert_eq!(x, 0.0);
}

#[test]
fn the_app_decides_what_the_text_becomes() {
    fn digits(cx: &mut Cx, _props: &()) -> Element<Msg> {
        let value = cx.state("value", String::new);
        let keep = value.setter();
        let only_digits = move |text: &str| keep.set(text.chars().filter(char::is_ascii_digit).collect::<String>());
        column().child(input(value.get().clone()).key("field").width(200).on_change(only_digits)).child(text("after"))
    }
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), component(digits, ()));
    ui.focus_key("field");
    ui.type_text("1a2");
    ui.type_text("b");
    ui.type_text("3");
    assert_eq!(value(&mut ui), "123");
}

#[test]
fn the_pointer_is_a_text_cursor_over_an_input() {
    let mut ui = ui("embo");
    assert_eq!(ui.cursor(), Cursor::Default);
    let position = ui.point_on("field");
    ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
    assert_eq!(ui.cursor(), Cursor::Text);
    assert!(ui.text_input_area().is_some());
}

#[test]
fn edits_can_be_undone_and_done_again() {
    let mut ui = ui("");
    ui.type_text("w");
    ui.type_text("i");
    ui.type_text("l");
    ui.type_text("d");
    ui.type_text(" ");
    ui.type_text("e");
    ui.type_text("m");
    ui.press(Key::Backspace);
    assert_eq!(value(&mut ui), "wild e");
    hold(&mut ui, CONTROL);
    ui.press(Key::Character('z'));
    assert_eq!(value(&mut ui), "wild em", "the last edit first");
    ui.press(Key::Character('z'));
    assert_eq!(value(&mut ui), "wild ", "then a run of typing all at once");
    ui.press(Key::Character('z'));
    ui.press(Key::Character('z'));
    assert_eq!(value(&mut ui), "");
    ui.press(Key::Character('z'));
    assert_eq!(value(&mut ui), "", "with nothing left to undo, nothing happens");
    ui.press(Key::Character('y'));
    hold(&mut ui, Modifiers { shift: true, ..CONTROL });
    ui.press(Key::Character('z'));
    assert_eq!(value(&mut ui), "wild ");
    hold(&mut ui, Modifiers::NONE);
    ui.type_text("x");
    hold(&mut ui, CONTROL);
    ui.press(Key::Character('y'));
    assert_eq!(value(&mut ui), "wild x");
}

#[test]
fn an_input_method_composes_in_place_before_the_text_arrives() {
    let mut ui = ui("ab");
    ui.press(Key::Left);
    ui.handle(Event::Compose("ni".to_owned()));
    assert_eq!(value(&mut ui), "ab", "what's being composed isn't the input's text yet");
    assert_eq!(texts(&mut ui), [("anib".to_owned(), 0.0)], "but it shows where it will go");
    ui.handle(Event::Compose(String::new()));
    ui.type_text("に");
    assert_eq!(value(&mut ui), "aにb");
    assert_eq!(texts(&mut ui), [("aにb".to_owned(), 0.0)]);
}

fn notes(cx: &mut Cx, starts_as: &&'static str) -> Element<Msg> {
    let value = cx.state("value", || starts_as.to_string());
    let keep = value.setter();
    let held = value.get().clone();
    column().child(text("above").key("above").focusable(true)).child(
        input(held.clone())
            .key("field")
            .multiline()
            .width(LETTER * 10.0)
            .on_change(move |text| keep.set(text.to_owned()))
            .on_submit(Msg::Sent(held)),
    )
}

fn notes_ui(starts_as: &'static str) -> Ui<Msg> {
    let mut ui = Ui::new(Size::new(400.0, 300.0), component(notes, starts_as));
    ui.focus_key("field");
    ui
}

#[test]
fn several_lines_wrap_and_grow_the_box() {
    let mut ui = notes_ui("one");
    let line = ui.rect("field").height;
    ui.type_text(" two three four");
    assert_eq!(ui.rect("field").height, line * 2.0, "the words wrap at the box's width, onto a second line");
    ui.press(Key::Enter);
    ui.type_text("five");
    assert_eq!(value(&mut ui), "one two three four\nfive");
    assert_eq!(ui.rect("field").height, line * 3.0);
}

#[test]
fn up_and_down_move_between_lines_and_stop_at_the_ends() {
    let mut ui = notes_ui("abcdef\nxy\n123456");
    ui.press(Key::Up);
    ui.type_text("-");
    assert_eq!(value(&mut ui), "abcdef\nxy-\n123456", "up from the end of a long line lands at the end of a short one");
    ui.press(Key::Up);
    ui.press(Key::Home);
    ui.type_text(">");
    ui.press(Key::End);
    ui.type_text("<");
    assert_eq!(value(&mut ui), ">abcdef<\nxy-\n123456", "Home and End keep to the line");
    ui.press(Key::Up);
    ui.type_text("^");
    (0..3).for_each(|_| assert!(ui.press(Key::Down).consumed));
    ui.type_text("$");
    assert_eq!(value(&mut ui), "^>abcdef<\nxy-\n123456$");
}

#[test]
fn a_selection_runs_across_lines_and_a_press_lands_on_the_line_under_it() {
    let mut ui = notes_ui("abcdef\nxyz");
    let field = ui.rect("field");
    let line = field.height / 2.0;
    ui.click(Point::new(field.x + LETTER * 2.2, field.y + line * 1.5));
    ui.type_text("-");
    assert_eq!(value(&mut ui), "abcdef\nxy-z");
    hold(&mut ui, SHIFT);
    ui.press(Key::Up);
    assert_eq!(ui.selection().as_deref(), Some("def\nxy-"));
    let commands = ui.display_list();
    let faint = |command: &&DrawCommand| matches!(command, DrawCommand::Rect { fill, .. } if fill.alpha < 0.5 && fill.alpha > 0.0);
    assert_eq!(commands.iter().filter(faint).count(), 2, "a box on each line it touches");
}

#[test]
fn control_enter_submits_several_lines_and_a_paste_keeps_its_line_breaks() {
    let clipboard = MemoryClipboard::default();
    let mut ui = notes_ui("");
    ui.set_platform(clipboard.clone());
    ui.type_text("a");
    ui.press(Key::Enter);
    ui.type_text("b");
    hold(&mut ui, CONTROL);
    ui.run_text_command(TextCommand::SelectAll);
    ui.press(Key::Character('c'));
    ui.press(Key::Character('v'));
    ui.press(Key::Character('v'));
    assert_eq!(value(&mut ui), "a\nba\nb");
    assert_eq!(ui.press(Key::Enter).messages, [Msg::Sent("a\nba\nb".to_owned())]);
}

#[test]
fn ordinary_text_can_be_selected_and_copied_when_it_says_so() {
    let clipboard = MemoryClipboard::default();
    let root = column()
        .size(400, 300)
        .child(text("wild hexling appears").key("words").selectable())
        .child(text("not for taking").key("fixed"));
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), root);
    ui.set_platform(clipboard.clone());
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let at = |letters: f32| Point::new(LETTER * letters, 8.0);
    ui.handle(Event::PointerDown { pointer, position: at(5.2), kind });
    ui.handle(Event::PointerMove { pointer, position: at(11.8), kind });
    ui.handle(Event::PointerUp { pointer, position: at(11.8) });
    assert_eq!(ui.marked_text().as_deref(), Some("hexling"));
    ui.handle(Event::PointerMove { pointer, position: at(11.8), kind });
    assert_eq!(ui.cursor(), Cursor::Text);
    hold_any(&mut ui, CONTROL);
    assert!(ui.press(Key::Character('c')).consumed);
    assert_eq!(clipboard.contents().as_deref(), Some("hexling"));
    hold_any(&mut ui, Modifiers::NONE);
    ui.click(at(1.0));
    ui.click(at(1.0));
    assert_eq!(ui.marked_text().as_deref(), Some("wild"));
    ui.click_key("fixed");
    assert_eq!(ui.marked_text(), None);
}

#[test]
fn a_drag_after_a_double_click_takes_whole_words() {
    let words = "one two three four";
    let page = column::<()>()
        .child(input(words).key("field").width(400).height(20).on_change(|_: &str| ()))
        .child(text(words).key("label").selectable());
    let mut ui = Ui::new(Size::new(400.0, 100.0), page);
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let id = ui.focus_key("field").then(|| ui.focused()).flatten().unwrap();
    let line = ui.text_layout(id).unwrap().lines[0].clone();
    let over = |letter: usize| (line.along(letter) + line.along(letter + 1)) * 0.5 - 0.1;
    for key in ["field", "label"] {
        let corner = ui.rect(key);
        let at = |letter: usize| Point::new(corner.x + over(letter), corner.y + 5.0);
        ui.tick(0.1);
        (0..10).for_each(|_| drop(ui.tick(0.1)));
        ui.click(at(9));
        ui.handle(Event::PointerDown { pointer, position: at(9), kind });
        let picked = |ui: &mut Ui<()>, letter: usize| {
            ui.handle(Event::PointerMove { pointer, position: at(letter), kind });
            if key == "field" { ui.selection() } else { ui.marked_text() }.unwrap()
        };
        assert_eq!(picked(&mut ui, 10), "three", "{key}");
        assert_eq!(picked(&mut ui, 15), "three four", "{key}");
        assert_eq!(picked(&mut ui, 5), "two three", "{key}");
        assert_eq!(picked(&mut ui, 1), "one two three", "{key}");
        assert_eq!(picked(&mut ui, 9), "three", "{key}");
        ui.handle(Event::PointerUp { pointer, position: at(9) });
    }
}

#[test]
fn undo_never_puts_back_what_another_value_had() {
    let form = |name: &str| {
        column().child(input(name.to_owned()).key("field").width(200).on_change(|text| Msg::Sent(text.to_owned())))
    };
    let mut ui = Ui::new(Size::new(400.0, 300.0), form("Ann"));
    ui.focus_key("field");
    ui.press(Key::End);
    ui.type_text("a");
    ui.set_root(form("Anna"));
    ui.layout();
    ui.set_root(form("Bob"));
    ui.layout();
    hold(&mut ui, CONTROL);
    assert_eq!(ui.press(Key::Character('z')).messages, []);
}

#[test]
fn an_input_methods_window_goes_beside_the_caret() {
    let mut ui = ui("hello world");
    ui.focus_key("field");
    let end = ui.caret_area().expect("the field has a caret");
    ui.handle(Event::Key(Key::Home));
    let start = ui.caret_area().expect("the field has a caret");
    assert!(end.x > start.x + 20.0, "{start:?} {end:?}");
    assert!(start.height < 40.0);
}

#[test]
fn a_password_in_view_is_only_its_dots() {
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 100.0), column().child(input("sesame").password().size(100, 20)));
    assert_eq!(ui.visible_texts(), ["••••••"]);
}
