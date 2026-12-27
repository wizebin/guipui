use std::env;
use std::fs;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use guipui::access::{AccessAction, Role};
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind, Shortcut};
use guipui::file::File;
use guipui::geometry::{Point, Size};
use guipui::paint::image::Textures;
use guipui::platform::MemoryClipboard;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_widgets::theme::Theme;
use guipui_window::app::Handle;

use crate::app::{App, Draft, Leaving, Msg, Over};
use crate::find::Way;
use crate::format::Format;
use crate::highlight::Tint;
use crate::overview::slices;
use crate::rows::{EDGE, LETTER, ROW, letters_to};
use crate::scratch::Scratch;
use crate::view;

const INTER: &[u8] = include_bytes!("../../../../crates/guipui-window/fonts/Inter.ttf");
const MONO: &[u8] = include_bytes!("../../fonts/JetBrainsMonoNL-Regular.ttf");
const WAIT: Duration = Duration::from_secs(60);

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(INTER.to_vec());
    fonts.load(MONO.to_vec());
    fonts
}

struct Bench {
    app: App,
    ui: Ui<Msg>,
    sent: Receiver<Msg>,
    clipboard: MemoryClipboard,
    scratch: Scratch,
}

impl Bench {
    fn new() -> Bench {
        let scratch = Scratch::new("app");
        let (handle, sent) = Handle::apart();
        let clipboard = MemoryClipboard::default();
        let app = App::new(handle, Some(scratch.path().join("config")), Some(Box::new(clipboard.clone())));
        let mut ui = Ui::new(Size::new(1280.0, 800.0), view::page(&app)).with_measure(fonts());
        ui.set_platform(clipboard.clone());
        Bench { app, ui, sent, clipboard, scratch }
    }

    fn sample() -> Bench {
        let mut bench = Bench::new();
        bench.send(Msg::Leave(Leaving::Sample));
        bench.settle();
        bench
    }

    fn with(contents: &[u8]) -> Bench {
        let mut bench = Bench::new();
        let path = bench.scratch.file("some.bin", contents);
        bench.open(File::at(path));
        bench
    }

    fn open(&mut self, file: File) {
        self.send(Msg::Leave(Leaving::Open(file)));
        self.settle();
    }

    fn send(&mut self, message: Msg) {
        self.answer(vec![message]);
    }

    fn answer(&mut self, messages: Vec<Msg>) {
        for message in messages {
            self.app.take(message, &mut self.ui);
            self.ui.set_root(view::page(&self.app));
        }
        let more = self.ui.run(0.05);
        if !more.is_empty() {
            self.answer(more);
        }
    }

    /// Hears from the threads until there's nothing more to wait for.
    fn settle(&mut self) {
        while self.app.busy.is_some()
            || (self.app.survey.slices.len() as u64) < slices(self.app.length())
            || self.app.finding.as_ref().is_some_and(|finding| finding.done.is_some())
        {
            let message = self.sent.recv_timeout(WAIT).expect("the work gets done");
            self.answer(vec![message]);
        }
    }

    fn press(&mut self, role: Role, name: &str) {
        let messages = self.ui.activate_role(role, name).messages;
        self.answer(messages);
        self.settle();
    }

    fn key(&mut self, key: Key) {
        let messages = self.ui.press(key).messages;
        self.answer(messages);
    }

    fn shifted(&mut self, key: Key) {
        self.ui.set_modifiers(Modifiers { shift: true, ..Modifiers::NONE });
        self.key(key);
        self.ui.set_modifiers(Modifiers::NONE);
    }

    fn write(&mut self, text: &str) {
        for letter in text.chars() {
            let messages = self.ui.type_text(&letter.to_string()).messages;
            self.answer(messages);
        }
    }

    fn point(&mut self, side: usize, place: u64, row: u64) -> Point {
        let corner = self.ui.rect(if side == 0 { "side-0" } else { "side-1" });
        let x = EDGE + (letters_to(place, self.app.columns(side)) as f32 + 0.5) * LETTER;
        Point::new(corner.x + x, corner.y + (row as f32 + 0.5) * ROW)
    }

    fn drag(&mut self, from: Point, to: Point) {
        let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
        let events = [
            Event::PointerMove { pointer, position: from, kind },
            Event::PointerDown { pointer, position: from, kind },
            Event::PointerMove { pointer, position: to, kind },
            Event::PointerUp { pointer, position: to },
        ];
        for event in events {
            let messages = self.ui.handle(event).messages;
            self.answer(messages);
        }
    }

    fn sees(&mut self, words: &str) -> bool {
        self.ui.visible_texts().iter().any(|text| text.contains(words))
    }

    fn bytes(&self) -> Vec<u8> {
        self.app.document.as_ref().unwrap().now().bytes(0..self.app.length()).unwrap()
    }
}

#[test]
fn begins_with_a_way_to_open_something() {
    let mut bench = Bench::new();
    assert!(bench.sees("Open a file of any size"));
    bench.press(Role::Button, "Look at a sample");
    assert!(bench.sees("Opened sample.bin"));
    assert!(bench.sees("42 59 54 45") || bench.sees("BYTES"));
}

#[test]
fn dragging_selects_on_both_sides() {
    let mut bench = Bench::with(&[7; 400]);
    let (from, to) = (bench.point(0, 2, 1), bench.point(0, 5, 2));
    bench.drag(from, to);
    let per_row = bench.app.rows.per_row;
    assert_eq!(bench.app.selection(), per_row + 2..per_row * 2 + 6);
    let (from, to) = (bench.point(1, 9, 0), bench.point(1, 3, 0));
    bench.drag(from, to);
    assert_eq!(bench.app.selection(), 3..10);
    assert!(bench.sees("0x3 to 0x9, 7 bytes"));
}

#[test]
fn keys_move_and_select() {
    let mut bench = Bench::with(&[7; 4000]);
    let per_row = bench.app.rows.per_row;
    bench.key(Key::Right);
    bench.key(Key::Down);
    assert_eq!(bench.app.selection(), per_row + 1..per_row + 2);
    bench.shifted(Key::Right);
    bench.shifted(Key::Right);
    assert_eq!(bench.app.selection(), per_row + 1..per_row + 4);
    bench.shifted(Key::Up);
    assert_eq!(bench.app.selection(), 3..per_row + 2);
    bench.key(Key::Home);
    assert_eq!(bench.app.selection(), 0..1);
    bench.key(Key::PageDown);
    assert_eq!(bench.app.selection().start, bench.app.rows.page() * per_row);
    bench.key(Key::End);
    assert_eq!(bench.app.selection().start % per_row, per_row - 1);
}

#[test]
fn typing_in_hex_and_text_changes_bytes() {
    let mut bench = Bench::with(b"abcdefgh");
    bench.write("7A5");
    assert_eq!(bench.bytes(), b"zRcdefgh");
    assert!(bench.sees("2 bytes changed"));
    bench.ui.focus_key("side-1");
    let entered = bench.ui.run(0.05);
    bench.answer(entered);
    bench.key(Key::Right);
    bench.write("X y");
    assert_eq!(bench.bytes(), b"zRX yfgh");
    bench.send(Msg::Undo);
    assert_eq!(bench.bytes(), b"zRX efgh");
    bench.send(Msg::Redo);
    assert_eq!(bench.bytes(), b"zRX yfgh");
    assert_eq!(fs::read(bench.scratch.path().join("some.bin")).unwrap(), b"abcdefgh");
    bench.press(Role::Button, "Save");
    assert_eq!(fs::read(bench.scratch.path().join("some.bin")).unwrap(), b"zRX yfgh");
    assert!(bench.sees("No changes"));
}

#[test]
fn copies_and_pastes_as_shown() {
    let mut bench = Bench::with(b"abcdefgh");
    bench.shifted(Key::Right);
    bench.send(Msg::Copy(None));
    assert_eq!(bench.clipboard.contents().as_deref(), Some("61 62"));
    bench.key(Key::Right);
    bench.send(Msg::Paste);
    assert_eq!(bench.bytes(), b"ababefgh");
    bench.send(Msg::Copy(Some(Format::Base64)));
    assert_eq!(bench.clipboard.contents().as_deref(), Some("ZQ=="));
}

#[test]
fn a_browser_pastes_by_way_of_a_field() {
    let mut bench = Bench::with(b"abcdefgh");
    bench.app.clipboard = None;
    bench.send(Msg::Paste);
    bench.write("0A ff");
    bench.key(Key::Enter);
    assert_eq!(bench.bytes(), b"\x0A\xFFcdefgh");
}

#[test]
fn a_highlight_is_made_edited_kept_and_deleted() {
    let mut bench = Bench::with(&[1, 0, 2, 0, 3, 0, 4, 0]);
    bench.shifted(Key::Right);
    bench.press(Role::Button, "Highlight");
    bench.write("Numbers");
    bench.press(Role::Radio, "Green");
    bench.press(Role::Button, "Keep");
    assert_eq!(bench.app.highlights.len(), 1);
    let made = bench.app.highlights[0].clone();
    assert_eq!((made.start, made.end, made.tint, made.name.as_str()), (0, 2, Tint::Green, "Numbers"));

    bench.press(Role::Button, "Edit Numbers");
    let Over::Highlight(draft) = bench.app.over.clone() else { panic!("it's being edited") };
    let format = Format::coded("u16le").unwrap();
    bench.send(Msg::Change(Draft { format, to: "0x9".to_owned(), ..draft.clone() }));
    bench.press(Role::Button, "Keep");
    assert!(bench.sees("Not an offset in this file"));
    bench.send(Msg::Change(Draft { format, to: "7".to_owned(), ..draft }));
    bench.press(Role::Button, "Keep");
    assert_eq!((bench.app.highlights[0].end, bench.app.highlights[0].format), (8, format));

    let path = bench.scratch.path().join("some.bin");
    bench.open(File::at(&path));
    assert_eq!(bench.app.highlights.len(), 1);
    bench.press(Role::Button, "Delete Numbers");
    bench.open(File::at(&path));
    assert!(bench.app.highlights.is_empty());
}

#[test]
fn going_to_an_offset() {
    let mut bench = Bench::with(&[7; 100_000]);
    bench.press(Role::Button, "Go to");
    bench.write("0x1F400");
    bench.press(Role::Button, "Go");
    assert!(bench.sees("past the end of the file"));
    for _ in 0..7 {
        bench.key(Key::Backspace);
    }
    bench.write("0xF400");
    bench.key(Key::Enter);
    assert_eq!(bench.app.selection().start, 0xF400);
    assert!(bench.app.rows.in_view().contains(&0xF400));
    assert_eq!(bench.ui.focused_key().as_deref(), Some("side-0"));
}

#[test]
fn finding_next_and_previous() {
    let mut contents = vec![0; 50_000];
    for place in [10, 20_000, 49_000] {
        contents[place..place + 5].copy_from_slice(b"mouse");
    }
    let mut bench = Bench::with(&contents);
    bench.press(Role::Button, "Find");
    bench.write("mouse");
    let mut places = Vec::new();
    for way in [Way::Next, Way::Next, Way::Next, Way::Next, Way::Previous] {
        bench.send(Msg::Find(way));
        bench.settle();
        places.push(bench.app.selection());
    }
    assert_eq!(places, [10..15, 20_000..20_005, 49_000..49_005, 10..15, 49_000..49_005]);
    bench.press(Role::Tab, "Hex");
    bench.send(Msg::FindWords("6d 6f 75 73 66".to_owned()));
    bench.press(Role::Button, "Next");
    assert!(bench.sees("Not found"));
}

#[test]
fn asks_before_losing_changes() {
    let mut bench = Bench::with(b"abc");
    bench.write("00");
    bench.send(Msg::Leave(Leaving::Sample));
    assert!(bench.sees("Save your changes?"));
    bench.press(Role::Button, "Cancel");
    assert_eq!(bench.app.length(), 3);
    bench.send(Msg::Leave(Leaving::Sample));
    bench.press(Role::Button, "Save");
    assert_eq!(fs::read(bench.scratch.path().join("some.bin")).unwrap(), b"\0bc");
    assert!(bench.app.length() > 3);
}

#[test]
fn a_format_for_each_side() {
    let mut bench = Bench::with(&[0xFF; 64]);
    bench.press(Role::ComboBox, "Format on the left");
    let choice = bench.ui.by_role(Role::MenuItem, "Binary");
    let messages = bench.ui.perform(choice.id, &AccessAction::Activate).unwrap().messages;
    bench.answer(messages);
    assert!(bench.sees("11111111 11111111"));
}

#[test]
fn the_wheel_scrolls_and_the_map_jumps() {
    let mut bench = Bench::with(&[1; 1_000_000]);
    let over = bench.point(0, 3, 3);
    let messages = bench.ui.scroll_by(over, ROW * 3.0 + 4.0).messages;
    bench.answer(messages);
    assert_eq!((bench.app.rows.top, bench.app.rows.into), (3, 4.0));
    let map = bench.ui.rect("map");
    let (middle, end) = (map.center(), Point::new(map.center().x, map.bottom() + 20.0));
    bench.drag(middle, middle);
    let shown = bench.app.rows.in_view();
    assert!(shown.contains(&500_000), "{shown:?}");
    bench.drag(middle, end);
    assert_eq!(bench.app.rows.in_view().end, 1_000_000);
}

#[test]
fn an_empty_file_is_fine() {
    let mut bench = Bench::with(b"");
    bench.key(Key::Down);
    bench.write("00");
    bench.send(Msg::SelectAll);
    bench.send(Msg::NewHighlight);
    bench.send(Msg::Find(Way::Next));
    assert!(bench.sees("Nothing here"));
}

#[test]
fn a_file_that_is_not_there_says_so() {
    let mut bench = Bench::new();
    let missing = bench.scratch.path().join("missing");
    bench.open(File::at(missing));
    assert!(bench.sees("That couldn't be opened."));
}

#[test]
fn everything_that_can_be_used_has_a_name() {
    let mut bench = Bench::sample();
    bench.send(Msg::OpenFind);
    for overlay in [Msg::Dismiss, Msg::NewHighlight] {
        bench.send(overlay);
        for node in bench.ui.access_tree() {
            assert!(!(node.focusable || node.pressable) || !node.name.is_empty(), "{:?} {:?}", node.role, node.key);
        }
    }
    let map = bench.ui.by_role(Role::Slider, "Map of the whole file");
    assert_eq!(map.value, Some(0.0));
}

#[test]
fn it_draws() {
    let Ok(folder) = env::var("BYTE_EXPLORER_SHOTS") else {
        return;
    };
    let mut bench = Bench::sample();
    let fonts = fonts();
    bench.ui.set_measure(fonts.clone());
    let shot = |bench: &mut Bench, name: &str| {
        for (theme, look) in [(Theme::DARK, "dark"), (Theme::LIGHT, "light")] {
            bench.app.theme = theme;
            bench.ui.set_root(view::page(&bench.app));
            bench.ui.run(0.5);
            let picture = bench.ui.render(2.0, &fonts, &Textures::new());
            picture.save_png(format!("{folder}/{name}-{look}.png")).expect("the picture saves");
        }
    };
    let (from, to) = (bench.point(0, 3, 4), bench.point(0, 11, 5));
    bench.drag(from, to);
    shot(&mut bench, "sample");
    bench.write("DEADBEEF");
    bench.send(Msg::NewHighlight);
    shot(&mut bench, "highlight");
}

#[test]
fn pressing_a_side_gives_it_the_focus() {
    let mut bench = Bench::sample();
    for side in [1, 0] {
        let at = bench.point(side, 3, 1);
        bench.drag(at, at);
        assert_eq!(bench.ui.focused_key(), Some(format!("side-{side}")));
        assert_eq!(bench.app.focused, Some(side));
    }
    let (from, outside) = (bench.point(1, 3, 1), Point::new(5.0, 5.0));
    bench.drag(from, outside);
    assert_eq!(bench.ui.focused_key().as_deref(), Some("side-1"));
}

#[test]
fn shortcuts_work_from_the_bytes() {
    let mut bench = Bench::sample();
    for (key, words) in [('j', "Go to offset"), ('l', "Go to offset"), ('f', "Previous")] {
        let messages = bench.ui.press_shortcut(&Shortcut::main(Key::Character(key))).messages;
        assert!(!messages.is_empty(), "{key}");
        bench.answer(messages);
        assert!(bench.sees(words), "{key}");
        bench.key(Key::Escape);
    }
}

/// Run with `BYTE_EXPLORER_HUGE=<file>` and `--release --nocapture` to see how long things take.
#[test]
fn a_huge_file_is_quick() {
    let Some(path) = env::var_os("BYTE_EXPLORER_HUGE") else {
        return;
    };
    let mut bench = Bench::new();
    let mut began = Instant::now();
    let mut lap = |what: &str| {
        eprintln!("{what}: {:.2} ms", began.elapsed().as_secs_f64() * 1000.0);
        began = Instant::now();
    };
    bench.send(Msg::Leave(Leaving::Open(File::at(&path))));
    while bench.app.busy.is_some() {
        let message = bench.sent.recv_timeout(WAIT).expect("it opens");
        bench.answer(vec![message]);
    }
    lap("open and show");
    bench.settle();
    lap("map of the whole file");
    let (length, over) = (bench.app.length(), bench.point(0, 3, 3));
    bench.send(Msg::MapTo(50.0));
    let top = bench.app.rows.top;
    lap("jump to the middle");
    for _ in 0..1000 {
        let messages = bench.ui.scroll_by(over, 11.0).messages;
        bench.answer(messages);
        bench.ui.display_list();
    }
    lap("1000 scrolls of half a row, each laid out");
    assert_eq!(bench.app.rows.top, top + 500);
    bench.send(Msg::MapTo(100.0));
    assert_eq!(bench.app.rows.in_view().end, length);
    bench.send(Msg::OpenFind);
    bench.send(Msg::FindWords("the needle".to_owned()));
    lap("jump to the end");
    bench.send(Msg::Find(Way::Next));
    bench.settle();
    lap("find near the end");
    assert!(bench.app.selection().start > length / 2);
    bench.send(Msg::Typed("AB".to_owned()));
    bench.send(Msg::Save);
    bench.settle();
    lap("change a byte and save");
    assert!(!bench.app.is_unsaved(), "{:?}", bench.app.status);
}

#[test]
fn a_phone_shows_the_bytes_above_the_panel() {
    let mut bench = Bench::sample();
    bench.ui.resize(Size::new(390.0, 760.0));
    bench.settle();
    let (bytes, panel) = (bench.ui.rect("side-0"), bench.ui.rect("panel"));
    assert!(bytes.height > 200.0 && bytes.x < 100.0, "{bytes:?}");
    assert!(panel.y >= bytes.bottom() && panel.width == 390.0, "{panel:?}");
}
