use guipui::element::{Code, Element, column, input, rich, row, text};
use guipui::event::{Event, Key, KeyChange, Modifiers, PointerId, PointerKind, PointerPhase, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::paint::image::Textures;
use guipui::platform::{MemoryClipboard, Platform};
use guipui::style::{Align, Float};
use guipui::text::commands::{Motion, TextCommand};
use guipui::text::fonts::Fonts;
use guipui::text::rich::{RichText, TextStyle};
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Text(String),
    Key(Key, bool),
    Pointer(&'static str, PointerPhase),
    Go,
}

const ROOM: Size = Size { width: 400.0, height: 400.0 };

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("../../guipui-window/fonts/Inter.ttf").to_vec());
    fonts
}

fn field(value: &str) -> Element<Msg> {
    input(value.to_owned()).key("field").width(300).on_change(|text| Msg::Text(text.to_owned()))
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    let mut ui = Ui::new(ROOM, root).with_measure(fonts());
    if ui.find("field").is_some() {
        ui.focus_key("field");
    }
    ui
}

fn caret(ui: &mut Ui<Msg>) -> usize {
    ui.typing().expect("a field has the focus").caret
}

fn command(ui: &mut Ui<Msg>, key: Key, shift: bool) -> Vec<Msg> {
    let meta = cfg!(target_os = "macos");
    ui.handle(Event::Modifiers(Modifiers { meta, control: !meta, shift, ..Modifiers::NONE }));
    let messages = ui.press(key).messages;
    ui.handle(Event::Modifiers(Modifiers::NONE));
    messages
}

fn said(words: &str) -> Vec<Msg> {
    vec![Msg::Text(words.to_owned())]
}

#[test]
fn a_refused_letter_leaves_the_caret_where_it_was() {
    let mut ui = ui(field("1234"));
    ui.press(Key::Home);
    ui.press(Key::Right);
    ui.press(Key::Right);
    assert_eq!(ui.type_text("a").messages, said("12a34"));
    ui.set_root(field("1234"));
    assert_eq!(caret(&mut ui), 2);
    assert_eq!(ui.type_text("9").messages, said("12934"));
    ui.set_root(field("12934"));
    assert_eq!(caret(&mut ui), 3);
    ui.type_text("a");
    ui.press(Key::Right);
    assert_eq!(caret(&mut ui), 4);
}

#[test]
fn a_refused_letter_is_not_something_to_undo() {
    let mut ui = ui(field("12"));
    ui.press(Key::End);
    ui.type_text("3");
    ui.set_root(field("123"));
    assert_eq!(command(&mut ui, Key::Character('z'), false), said("12"));
    ui.set_root(field("12"));
    ui.type_text("a");
    ui.set_root(field("12"));
    assert_eq!(command(&mut ui, Key::Character('z'), true), said("123"), "what was undone can still be redone");
    ui.set_root(field("123"));
    ui.type_text("a");
    ui.set_root(field("123"));
    assert_eq!(command(&mut ui, Key::Character('z'), false), said("12"), "one undo goes past what was refused");
}

#[test]
fn arrows_cross_text_read_the_other_way() {
    let words = ["abc אבג", "אבג abc", "ab אב cd", "אב 12 ג"];
    for words in words {
        let letters = words.chars().count();
        for (leftmost, across, back) in [(true, Key::Right, Key::Left), (false, Key::Left, Key::Right)] {
            let mut ui = ui(field(words));
            for _ in 0..letters {
                ui.press(back);
            }
            let across_to = |ui: &mut Ui<Msg>| ui.caret_area().unwrap().x;
            let mut last = across_to(&mut ui);
            for step in 0..letters {
                ui.press(across);
                let now = across_to(&mut ui);
                assert!(if leftmost { now > last } else { now < last }, "{words:?} step {step}: {last} then {now}");
                last = now;
            }
            ui.press(across);
            assert_eq!(across_to(&mut ui), last, "{words:?} ends");
        }
    }
}

#[test]
fn a_word_move_ends_beside_lines_read_the_other_way() {
    for words in ["\nשלום עולם \n", "\nשלום עולם abc", "a\nשלום abc\n\nc", "שלום\n \nשלום", "\n\nשלום\n\n"]
    {
        for at in words.char_indices().map(|(at, _)| at).chain([words.len()]) {
            for motion in [Motion::WordLeft, Motion::WordRight] {
                let mut ui = ui(field(words).multiline());
                ui.select("field", at..at);
                ui.run_text_command(TextCommand::Move(motion));
                assert!(words.is_char_boundary(caret(&mut ui)), "{words:?} from {at}");
            }
        }
    }
    let words = "\nשלום\n";
    for (from, motion, to) in [(1, Motion::WordRight, 0), (words.len() - 1, Motion::WordLeft, words.len())] {
        let mut ui = ui(field(words).multiline());
        ui.select("field", from..from);
        ui.run_text_command(TextCommand::Move(motion));
        assert_eq!(caret(&mut ui), to);
    }
}

#[test]
fn the_caret_passes_lines_too_narrow_for_a_letter() {
    let words = "שלום עולם héllo 👨\u{200d}👩\u{200d}👧 wörlde\u{301}\u{301} x";
    let narrow = Fonts::new();
    narrow.load(include_bytes!("fonts/Anton-Regular.ttf").to_vec());
    let ends = [0, words.len()];
    for (motion, [from, to]) in [
        (Motion::Left, ends),
        (Motion::WordLeft, ends),
        (Motion::Right, [ends[1], ends[0]]),
        (Motion::WordRight, [ends[1], ends[0]]),
    ] {
        for width in 10..60 {
            let mut ui = ui(column().child(field(words).multiline().width(width))).with_measure(narrow.clone());
            let line_of = |ui: &mut Ui<Msg>, at: usize| {
                ui.select("field", at..at);
                ui.caret_area().unwrap().y
            };
            let last = line_of(&mut ui, to);
            let mut line = line_of(&mut ui, from);
            assert!(line.min(last) < 5.0, "{motion:?} at {width}: the first letter is {line} or {last} down");
            for step in 0..words.len() {
                ui.run_text_command(TextCommand::Move(motion));
                let now = ui.caret_area().unwrap().y;
                assert!(
                    (now - last).abs() <= (line - last).abs(),
                    "{motion:?} at {width}, step {step}: {line} then {now}"
                );
                line = now;
            }
            assert_eq!(line, last, "{motion:?} at {width}");
        }
    }
}

#[test]
fn what_is_pasted_keeps_its_lines_and_tabs() {
    let pasted = |element: Element<Msg>| {
        let mut ui = ui(element);
        let mut clipboard = MemoryClipboard::default();
        clipboard.write_clipboard("one\r\ntwo\tx\rthree");
        ui.set_platform(clipboard);
        command(&mut ui, Key::Character('v'), false)
    };
    assert_eq!(pasted(field("").multiline()), said("one\ntwo\tx\nthree"));
    assert_eq!(pasted(field("").multiline().code(Code::default())), said("one\ntwo    x\nthree"));
    assert_eq!(pasted(field("")), said("one two x three"));
}

#[test]
fn every_way_of_ending_a_line_draws_and_is_pressed() {
    let texts = [
        "a\rb",
        "ééé\ra\rb",
        "a\n\réb",
        "éé\u{2029}abcdef",
        "你好\u{2029}aéb你",
        "é\r\nbéc",
        "x\u{85}你y",
        "résumé\r\r\nnaïve",
        "\r\n",
        "é\u{1c}é\u{b}é\u{c}é",
    ];
    for words in texts {
        let styled = RichText::new().styled(words, TextStyle::new().bold());
        let split = RichText::new().styled(&words[..0], TextStyle::new()).styled(words, TextStyle::new().italic());
        for element in
            [text(words).selectable(), rich(styled).selectable(), rich(split).selectable(), field(words).multiline()]
        {
            let fonts = fonts();
            let mut ui: Ui<Msg> = Ui::new(ROOM, element).with_measure(fonts.clone());
            ui.render(1.0, &fonts, &Textures::new());
            for down in [5.0, 25.0, 45.0] {
                ui.click(Point::new(5.0, down));
                ui.render(1.0, &fonts, &Textures::new());
            }
        }
    }
}

#[test]
fn a_caret_after_another_ending_is_on_the_next_line() {
    for ending in ["\n", "\r", "\r\n", "\u{2029}"] {
        let words = format!("éé{ending}ab");
        let mut ui = ui(field(&words).multiline());
        ui.press(Key::End);
        let low = ui.caret_area().unwrap();
        ui.press(Key::Home);
        assert_eq!(caret(&mut ui), 4 + ending.len(), "{ending:?}");
        assert_eq!(ui.caret_area().unwrap().y, low.y);
    }
}

#[test]
fn composing_is_over_once_the_focus_leaves() {
    let root = || column().child(field("abc")).child(input("z").key("other").width(100));
    let mut ui = ui(root());
    let shown = |ui: &mut Ui<Msg>| format!("{:?}", ui.display_list()).contains("abcXYZ");
    ui.handle(Event::Compose("XYZ".into()));
    assert!(shown(&mut ui));
    ui.focus_key("other");
    ui.focus_key("field");
    assert!(!shown(&mut ui));
}

#[test]
fn whatever_heard_a_key_go_down_hears_it_come_up() {
    let told = |change: &KeyChange| Some(Msg::Key(change.key, change.down));
    let root = column()
        .child(row().key("game").size(50, 50).focusable(true).on_key_change(told))
        .child(row().key("button").size(50, 50).focusable(true).on_press(Msg::Go));
    let mut ui = ui(root);
    let key = Key::Character('w');
    let change = |down| Event::KeyChange(KeyChange { key, down });
    ui.focus_key("game");
    assert_eq!(ui.handle(change(true)).messages, [Msg::Key(key, true)]);
    ui.click_key("button");
    assert_eq!(ui.handle(change(false)).messages, [Msg::Key(key, false)]);
    ui.focus_key("game");
    ui.handle(change(true));
    ui.focus_key("button");
    assert_eq!(ui.handle(Event::LetGo).messages, [Msg::Key(key, false)]);
    ui.handle(change(true));
    ui.focus_key("game");
    assert!(ui.handle(change(false)).messages.is_empty(), "it never heard it go down");
}

#[test]
fn a_touch_held_still_is_not_forgotten() {
    let pad = |name| row().key(name).size(100, 100).on_pointer(move |event| Msg::Pointer(name, event.phase));
    let mut ui = ui(column().child(pad("stick")).child(pad("fire")));
    let kind = PointerKind::Touch;
    let down = |pointer, y| Event::PointerDown { pointer: PointerId(pointer), position: Point::new(20.0, y), kind };
    ui.handle(down(1, 20.0));
    ui.run(6.0);
    assert_eq!(ui.handle(down(2, 120.0)).messages, [Msg::Pointer("fire", PointerPhase::Down)]);
    let position = Point::new(30.0, 20.0);
    let moved = ui.handle(Event::PointerMove { pointer: PointerId(1), position, kind });
    assert_eq!(moved.messages, [Msg::Pointer("stick", PointerPhase::Move)]);
    let lifted = ui.handle(Event::PointerUp { pointer: PointerId(1), position });
    assert_eq!(lifted.messages, [Msg::Pointer("stick", PointerPhase::Up)]);
}

#[test]
fn end_stays_on_a_line_wrapped_without_a_space() {
    for words in ["你好".repeat(40), "abcdefghij".repeat(12)] {
        let mut ui = ui(field(&words).multiline());
        command(&mut ui, if cfg!(target_os = "macos") { Key::Up } else { Key::Home }, false);
        let start = ui.caret_area().unwrap();
        ui.press(Key::End);
        let end = ui.caret_area().unwrap();
        assert_eq!(end.y, start.y);
        assert!(end.x > start.x + 200.0);
        ui.press(Key::End);
        assert_eq!(ui.caret_area().unwrap(), end, "again does nothing");
        ui.press(Key::Down);
        let below = ui.caret_area().unwrap();
        assert!(below.y > end.y && (below.x - end.x).abs() < 20.0, "{end:?} {below:?}");
        ui.press(Key::Home);
        assert!(ui.caret_area().unwrap().y == below.y || words.starts_with('a'));
    }
}

#[test]
fn a_shortcut_behind_a_dialog_is_out_of_reach() {
    let dialog = || {
        let ok = row().key("ok").size(20, 20).focusable(true).on_press(Msg::Go);
        column().focus_scope().float(Float::below()).size(100, 100).child(ok)
    };
    let behind = || row().size(10, 10).shortcut(Shortcut::new(Key::Delete), Msg::Go);
    let mut ui = ui(column().child(behind()));
    assert_eq!(ui.press(Key::Delete).messages, [Msg::Go]);
    ui.set_root(column().child(behind()).child(dialog()));
    assert!(ui.press(Key::Delete).messages.is_empty());
    let within = dialog().shortcut(Shortcut::new(Key::Delete), Msg::Go);
    ui.set_root(column().child(within));
    assert_eq!(ui.press(Key::Delete).messages, [Msg::Go]);
}

#[test]
fn text_with_no_fonts_is_nothing_rather_than_a_crash() {
    let fonts = Fonts::new();
    let root =
        column().child(text("hi")).child(field("abc")).child(rich(RichText::new().styled("x", TextStyle::new())));
    let mut ui = Ui::new(ROOM, root).with_measure(fonts.clone());
    ui.focus_key("field");
    ui.press(Key::Left);
    ui.type_text("d");
    ui.render(1.0, &fonts, &Textures::new());
}

#[test]
fn a_password_gives_away_neither_its_length_nor_its_letters() {
    let secret = |words: &str| column().align(Align::Start).child(input(words.to_owned()).key("secret").password());
    let width = |words: &str| ui(secret(words)).rect("secret").width;
    assert_eq!(width("a"), width("correct horse battery staple"));
    assert!(!format!("{:?}", ui(secret("hunter2")).layout().nodes[1].content).contains("hunter2"));
}

#[test]
fn an_element_of_your_own_hears_what_is_pasted() {
    let own = || column().key("own").size(50, 50).focusable(true).on_paste(|text: &str| Msg::Text(text.to_owned()));
    let mut ui = Ui::new(ROOM, column().child(own()));
    let mut clipboard = MemoryClipboard::default();
    clipboard.write_clipboard("two words");
    ui.set_platform(clipboard);
    assert_eq!(ui.press_shortcut(&Shortcut::main(Key::Character('v'))).messages, []);
    ui.focus_key("own");
    assert_eq!(ui.press_shortcut(&Shortcut::main(Key::Character('v'))).messages, [Msg::Text("two words".to_owned())]);
    let (response, wanted) = ui.without_clipboard(|ui| ui.press_shortcut(&Shortcut::main(Key::Character('v'))));
    assert!(response.messages.is_empty() && wanted);
}
