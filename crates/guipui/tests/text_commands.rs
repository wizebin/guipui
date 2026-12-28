use std::sync::{Arc, Mutex};

use guipui::component::{Cx, component};
use guipui::element::{Code, Element, column, input};
use guipui::event::{Direction, Event, Key, Shortcut};
use guipui::geometry::Size;
use guipui::keymap::Keymap;
use guipui::paint::Color;
use guipui::text::commands::{Motion, SeenKey, TextCommand};
use guipui::text::plugin::{Edits, Plugin};
use guipui::ui::{Options, Ui};

const MARKED: Color = Color::hex(0x12_3456);
const THREE: &str = "one\n    two two\nthree";

#[derive(Clone, Copy, PartialEq)]
struct Given {
    start: &'static str,
    code: bool,
}

fn page(cx: &mut Cx, given: &Given) -> Element<SeenKey> {
    let words = cx.state("words", || given.start.to_owned());
    let write = words.setter();
    let shout = Plugin::new("shout").command("shout", "Shout", Shortcut::new(Key::Function(5)), |writing| {
        Edits::replace(writing.selected(), writing.selected_text().to_uppercase())
    });
    let field = input(words.get())
        .key("field")
        .multiline()
        .plugin(shout)
        .plugin(Plugin::matches(MARKED))
        .plugin(Plugin::close_pairs())
        .on_change(move |text| write.set(text.to_owned()));
    column()
        .on_keys(SeenKey::clone)
        .child(column().key("above").size(20, 20).focusable(true))
        .child(if given.code { field.code(Code::default()) } else { field })
        .child(input("line").key("line"))
        .child(column().key("below").size(20, 20).focusable(true))
}

fn ui(start: &'static str, code: bool) -> Ui<SeenKey> {
    let mut ui = Ui::new(Size::new(400.0, 400.0), component(page, Given { start, code }));
    ui.focus_key("field");
    ui
}

fn said(ui: &mut Ui<SeenKey>) -> String {
    ui.find("field").and_then(|node| node.text()).unwrap_or_default().to_owned()
}

fn run(ui: &mut Ui<SeenKey>, commands: &[TextCommand]) {
    commands.iter().for_each(|command| drop(ui.run_text_command(*command)));
}

fn shown(ui: &mut Ui<SeenKey>) -> String {
    let typing = ui.typing().expect("a field has the focus");
    format!("{}|{}", &typing.text[..typing.caret], &typing.text[typing.caret..])
}

#[test]
fn every_command_has_a_name_of_its_own_and_keys_that_can_be_read() {
    let mut names: Vec<&str> = TextCommand::all().map(TextCommand::name).collect();
    assert!(names.iter().all(|name| name.starts_with("text.")));
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), TextCommand::all().count());
    let bare: Vec<TextCommand> = TextCommand::all().filter(|command| command.shortcuts().is_empty()).collect();
    if cfg!(target_os = "macos") {
        assert_eq!(bare, []);
    } else {
        assert_eq!(bare, [TextCommand::Delete(Motion::LineStart), TextCommand::Delete(Motion::LineEnd)]);
    }
    assert_eq!(TextCommand::named("text.line_end"), Some(TextCommand::Move(Motion::LineEnd)));
}

#[test]
#[cfg(target_os = "macos")]
fn command_and_the_arrows_keep_to_the_line() {
    let mut ui = ui(THREE, false);
    let command = |key: Key| Shortcut::new(key).meta();
    ui.press_shortcut(&command(Key::Left));
    assert_eq!(shown(&mut ui), "one\n    two two\n|three");
    ui.press_shortcut(&command(Key::Right));
    ui.press_shortcut(&command(Key::Backspace));
    assert_eq!(shown(&mut ui), "one\n    two two\n|");
    ui.press_shortcut(&command(Key::Up));
    assert_eq!(shown(&mut ui), "|one\n    two two\n");
    ui.press_shortcut(&command(Key::Down));
    assert_eq!(shown(&mut ui), "one\n    two two\n|");
}

#[test]
fn the_start_of_a_line_of_code_is_its_first_letter_and_then_its_margin() {
    use Motion::*;
    use TextCommand::*;
    let mut ui = ui(THREE, true);
    run(&mut ui, &[Move(Up), Move(LineStart)]);
    assert_eq!(shown(&mut ui), "one\n    |two two\nthree");
    run(&mut ui, &[Move(LineStart)]);
    assert_eq!(shown(&mut ui), "one\n|    two two\nthree");
    run(&mut ui, &[Delete(LineStart)]);
    assert_eq!(shown(&mut ui), "one|    two two\nthree", "from the margin it joins the line above");
    run(&mut ui, &[Delete(LineEnd), Delete(LineEnd)]);
    assert_eq!(shown(&mut ui), "one|three");
}

#[test]
fn going_up_and_down_keeps_to_where_it_set_out_from() {
    use Motion::*;
    use TextCommand::*;
    let mut ui = ui("a long line\nab\nanother line", false);
    run(&mut ui, &[Move(Up)]);
    assert_eq!(shown(&mut ui), "a long line\nab|\nanother line");
    run(&mut ui, &[Move(Up)]);
    assert_eq!(shown(&mut ui), "a long line|\nab\nanother line");
    run(&mut ui, &[Move(Down), Move(Down)]);
    assert_eq!(shown(&mut ui), "a long line\nab\nanother line|");
}

#[test]
fn the_arrows_stay_in_a_field_of_many_lines_unless_told_otherwise() {
    let mut staying = ui(THREE, false);
    run(&mut staying, &[TextCommand::Move(Motion::Start)]);
    for key in [Key::Left, Key::Up] {
        assert!(staying.press(key).consumed);
    }
    staying.handle(Event::Nav(Direction::Down));
    assert_eq!(staying.focused_key().as_deref(), Some("line"), "a controller can still leave");
    assert!(!staying.handle(Event::Key(Key::Down)).consumed, "and so can the keys from a field of one line");

    let options = Options { arrows_leave_text: true, ..Options::default() };
    let mut leaving = ui(THREE, false).with_options(options);
    run(&mut leaving, &[TextCommand::Move(Motion::Start)]);
    let left_alone = |ui: &mut Ui<SeenKey>, key: Key| !ui.handle(Event::Key(key)).consumed;
    assert!(left_alone(&mut leaving, Key::Up) && left_alone(&mut leaving, Key::Left));
    assert!(leaving.press(Key::Right).consumed);
}

#[test]
fn lines_move_and_are_copied_and_deleted_with_their_cursors() {
    use Motion::*;
    use TextCommand::*;
    let mut ui = ui("a\nbb\nc", true);
    run(&mut ui, &[Move(Up), MoveLinesUp]);
    assert_eq!(shown(&mut ui), "b|b\na\nc");
    run(&mut ui, &[MoveLinesUp, MoveLinesDown, MoveLinesDown]);
    assert_eq!(shown(&mut ui), "a\nc\nb|b");
    run(&mut ui, &[CopyLinesDown]);
    assert_eq!(shown(&mut ui), "a\nc\nbb\nb|b");
    run(&mut ui, &[Undo, CopyLinesUp]);
    assert_eq!(shown(&mut ui), "a\nc\nb|b\nbb");
    run(&mut ui, &[DeleteLines, DeleteLines]);
    assert_eq!(shown(&mut ui), "a\nc|");
    run(&mut ui, &[LineAbove]);
    assert_eq!(shown(&mut ui), "a\n|\nc");
    run(&mut ui, &[Move(Down), LineBelow]);
    assert_eq!(shown(&mut ui), "a\n\nc\n|");
    run(&mut ui, &[Move(Start), SelectLine, SelectLine]);
    assert_eq!(ui.selection().as_deref(), Some("a\n\n"));
    assert_eq!(said(&mut ui), "a\n\nc\n");
}

#[test]
fn a_keymap_changes_what_the_keys_do_to_text() {
    let mut ui = ui(THREE, false);
    let f3 = Shortcut::new(Key::Function(3));
    ui.set_keymap(Keymap::parse("text.line_start = f3, alt+q\ntext.left = none\nshout = f7"));
    ui.press_shortcut(&f3);
    assert_eq!(shown(&mut ui), "one\n    two two\n|three");
    ui.press(Key::End);
    ui.press_shortcut(&Shortcut::new(Key::Character('q')).alt());
    assert_eq!(shown(&mut ui), "one\n    two two\n|three");
    assert!(!ui.press(Key::Home).consumed && !ui.handle(Event::Key(Key::Left)).consumed, "their usual keys are free");
    run(&mut ui, &[TextCommand::Select(Motion::LineEnd)]);
    ui.press(Key::Function(5));
    assert_eq!(said(&mut ui), THREE);
    ui.press(Key::Function(7));
    assert_eq!(said(&mut ui), "one\n    two two\nTHREE");
}

#[test]
fn what_listens_for_keys_hears_what_each_one_did() {
    let mut ui = ui("", false);
    let seen = |ui: &mut Ui<SeenKey>, key| ui.press(key).messages.pop().and_then(|seen| seen.command);
    assert_eq!(seen(&mut ui, Key::Enter).as_deref(), Some("text.new_line"));
    assert_eq!(seen(&mut ui, Key::Function(5)).as_deref(), Some("shout"));
    assert_eq!(seen(&mut ui, Key::Function(6)), None);
    let typed = ui.type_text("k").messages;
    assert_eq!(typed, [SeenKey { shortcut: Shortcut::new(Key::Character('k')), command: None }]);
    ui.set_focus(None);
    assert_eq!(ui.press(Key::Function(6)).messages.len(), 1, "with the focus nowhere, it still hears");
    let there = ui.type_over(0, 0, "x", 1, 1);
    assert!(!there.consumed, "nothing to type in");
}

#[test]
fn pairs_close_themselves_and_go_round_what_is_selected() {
    use Motion::*;
    use TextCommand::*;
    let mut ui = ui("", false);
    ui.type_text("(");
    assert_eq!(shown(&mut ui), "(|)");
    ui.type_text(")");
    assert_eq!(shown(&mut ui), "()|");
    ui.type_text("a");
    run(&mut ui, &[Select(WordLeft)]);
    ui.type_text("[");
    assert_eq!(said(&mut ui), "()[a]");
    assert_eq!(ui.selection().as_deref(), Some("a"));
    run(&mut ui, &[Move(End), Move(Left)]);
    ui.type_over(4, 4, "\"", 5, 5);
    assert_eq!(said(&mut ui), "()[a\"]", "a quote after a letter ends one");
}

#[test]
fn matches_are_marked_only_while_something_is_selected() {
    let mut ui = ui(THREE, false);
    let marks = |ui: &mut Ui<SeenKey>| {
        let white = format!("fill: {:?}", MARKED);
        ui.display_list().iter().filter(|command| format!("{command:?}").contains(&white)).count()
    };
    assert_eq!(marks(&mut ui), 0);
    let start = THREE.find("two").unwrap();
    ui.type_over(start, start, "", start, start + 3);
    assert_eq!(marks(&mut ui), 1);
    ui.set_focus(None);
    assert_eq!(marks(&mut ui), 0);
}

#[test]
fn a_plugin_that_asks_for_nonsense_changes_nothing() {
    let asked = Arc::new(Mutex::new(0));
    let counted = asked.clone();
    let odd = Plugin::new("odd").command("odd", "Odd", Shortcut::new(Key::Function(2)), move |_| {
        *counted.lock().unwrap() += 1;
        Edits::replace(1..2, "x").cursors([(900, 900)])
    });
    let mut ui = Ui::new(Size::new(300.0, 100.0), input("é").key("field").plugin(odd).on_change(str::to_owned));
    ui.focus_key("field");
    assert_eq!(ui.press(Key::Function(2)).messages, Vec::<String>::new());
    ui.type_text("!");
    assert_eq!(*asked.lock().unwrap(), 1);
}
