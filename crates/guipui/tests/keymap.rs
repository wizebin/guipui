use guipui::command::Command;
use guipui::element::{Element, column, input, text};
use guipui::event::{Event, Key, Modifiers, Shortcut};
use guipui::geometry::Size;
use guipui::keymap::Keymap;
use guipui::platform::MemoryClipboard;
use guipui::text::commands::TextCommand;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save,
    Undo,
    Redo,
    Copy,
    Typed(String),
    Chose(Shortcut),
}

const COMMAND: Modifiers = Modifiers { control: true, ..Modifiers::NONE };

fn control(letter: char) -> Shortcut {
    Shortcut::new(Key::Character(letter)).control()
}

fn root() -> Element<Msg> {
    holding("words")
}

fn holding(words: &str) -> Element<Msg> {
    let redo = Command::simple("redo", "", Msg::Redo).shortcut(control('z').shift()).also(control('y'));
    column()
        .command(Command::simple("save", "", Msg::Save).shortcut(control('s')).private())
        .command(Command::simple("undo", "", Msg::Undo).shortcut(control('z')).checked(true))
        .command(redo)
        .command(Command::simple("copy", "", Msg::Copy).shortcut(control('c')))
        .child(input(words.to_owned()).key("field").on_change(|typed| Msg::Typed(typed.to_owned())))
        .child(text("read me").key("text").selectable())
        .child(column().key("button").size(20, 20).focusable(true))
        .child(column().key("chooser").size(20, 20).on_shortcut(Msg::Chose))
}

fn ui() -> Ui<Msg> {
    Ui::new(Size::new(300.0, 200.0), root())
}

#[test]
fn shortcuts_are_written_and_read_back() {
    let samples = ["ctrl+shift+s", "cmd+[", "f12", "ctrl++", "alt+pageup", "space", "a", "ctrl+alt+shift+cmd+left"];
    for words in samples {
        let shortcut: Shortcut = words.parse().expect(words);
        assert_eq!(shortcut.words(), words);
    }
    assert_eq!("Option+Return".parse(), Ok(Shortcut::new(Key::Enter).alt()));
    assert!("hyper+k".parse::<Shortcut>().is_err() && "".parse::<Shortcut>().is_err());
    let shown = control('s').shift().to_string();
    assert_eq!(shown, if cfg!(target_os = "macos") { "⌃⇧S" } else { "Ctrl+Shift+S" });
}

#[test]
fn a_keymap_survives_being_saved_and_a_bad_line() {
    let mut keymap = Keymap::default();
    keymap.set("save", Some(control('=')));
    keymap.set("undo", None);
    assert_eq!(keymap.to_string(), "save = ctrl+=\nundo = none\n");
    assert_eq!(Keymap::parse(&keymap.to_string()), keymap);
    let mended = Keymap::parse("nonsense\nsave = ctrl+=\nredo = hyper+q\n = f1\n\nundo = none");
    assert_eq!(mended, keymap);
}

#[test]
fn a_changed_shortcut_replaces_every_usual_one_and_beats_the_others() {
    let mut ui = ui();
    let press = |ui: &mut Ui<Msg>, shortcut| ui.press_shortcut(&shortcut).messages;
    assert_eq!(press(&mut ui, control('y')), [Msg::Redo]);
    let mut keymap = Keymap::default();
    keymap.set("redo", Some(control('r')));
    keymap.set("save", Some(control('z')));
    keymap.set("undo", None);
    ui.set_keymap(keymap);
    assert_eq!(press(&mut ui, control('r')), [Msg::Redo]);
    assert_eq!(press(&mut ui, control('y')), [], "the other key goes too");
    assert_eq!(press(&mut ui, control('z')), [Msg::Save]);
    let undo = ui.commands().into_iter().find(|info| &*info.name == "undo").expect("it's offered");
    assert_eq!((undo.shortcut, undo.usual_shortcut, undo.checked), (None, Some(control('z')), Some(true)));
    assert!(ui.key_is_private(&control('z')) && !ui.key_is_private(&control('r')));
}

#[test]
fn choosing_undo_or_copy_from_a_menu_acts_on_the_field_being_typed_in() {
    let clipboard = MemoryClipboard::default();
    let mut ui = ui();
    ui.set_platform(clipboard.clone());
    ui.focus_key("button");
    assert_eq!(ui.choose_command("undo").messages, [Msg::Undo]);
    ui.focus_key("field");
    ui.run_text_command(TextCommand::SelectAll);
    assert!(ui.text_takes(&control('c')) && !ui.text_takes(&control('s')));
    assert_eq!(ui.choose_command("copy").messages, []);
    assert_eq!(ui.type_text("!").messages, [Msg::Typed("!".to_owned())]);
    ui.set_root(holding("!"));
    assert_eq!(ui.choose_command("undo").messages, [Msg::Typed("words".to_owned())]);
    assert_eq!(ui.choose_command("save").messages, [Msg::Save], "a field has no use for it");
    assert_eq!(ui.choose_command("nothing").messages, []);
}

#[test]
fn undo_is_for_the_document_once_a_field_has_nothing_to_take_back() {
    let mut ui = ui();
    ui.focus_key("field");
    assert!(!ui.text_takes(&control('z')));
    assert_eq!(ui.press_shortcut(&control('z')).messages, [Msg::Undo]);
    assert_eq!(ui.choose_command("undo").messages, [Msg::Undo]);
    ui.type_text("!");
    assert!(!ui.text_takes(&control('z')), "a letter that's refused");
    ui.type_text("!");
    ui.set_root(holding("words!"));
    ui.layout();
    assert!(ui.text_takes(&control('z')));
    assert_eq!(ui.press_shortcut(&control('z')).messages, [Msg::Typed("words".to_owned())]);
    ui.set_root(holding("words"));
    assert_eq!(ui.press_shortcut(&control('z')).messages, [Msg::Undo]);
}

#[test]
fn whatever_is_choosing_a_shortcut_hears_every_key() {
    let mut ui = ui();
    ui.focus_key("button");
    assert!(!ui.takes_shortcuts());
    ui.focus_key("chooser");
    assert!(ui.takes_shortcuts());
    let chose = |shortcut: Shortcut| vec![Msg::Chose(shortcut)];
    assert_eq!(ui.press_shortcut(&control('s')).messages, chose(control('s')), "and it doesn't save");
    for key in [Key::Tab, Key::Escape, Key::Enter] {
        assert_eq!(ui.press(key).messages, chose(Shortcut::new(key)));
    }
    assert_eq!(ui.type_text("k").messages, chose(Shortcut::new(Key::Character('k'))));
    assert_eq!(ui.type_text(" ").messages, chose(Shortcut::new(Key::Space)));
    ui.handle(Event::Modifiers(COMMAND));
    assert_eq!(ui.press(Key::Delete).messages, chose(Shortcut::new(Key::Delete).control()));
}
