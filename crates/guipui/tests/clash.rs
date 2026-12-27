use std::sync::Mutex;

use guipui::command::Command;
use guipui::element::{Code, Element, column, input};
use guipui::event::{Key, Shortcut};
use guipui::geometry::Size;
use guipui::ui::Ui;
use log::{LevelFilter, Log, Metadata, Record};

static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Listener;

impl Log for Listener {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        SAID.lock().unwrap().push(record.args().to_string());
    }

    fn flush(&self) {}
}

fn page(shortcut: Shortcut) -> Element<&'static str> {
    let editor = input("one").key("editor").code(Code::default()).on_change(|_| "changed");
    column().size(200, 200).command(Command::simple("run", "", "run").shortcut(shortcut)).child(editor)
}

#[test]
fn a_shortcut_the_code_editor_takes_is_told_of_once() {
    log::set_logger(&Listener).unwrap();
    log::set_max_level(LevelFilter::Warn);
    let enter = Shortcut::main(Key::Enter);
    let mut ui = Ui::new(Size::new(200.0, 200.0), page(Shortcut::main(Key::Character('j'))));
    ui.focus_key("editor");
    assert_eq!(ui.press_shortcut(&enter).messages, ["changed"]);
    assert!(SAID.lock().unwrap().is_empty());

    ui.set_root(page(enter));
    for _ in 0..2 {
        assert_eq!(ui.press_shortcut(&enter).messages, ["changed"]);
    }
    let said = SAID.lock().unwrap();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("\"run\"") && said[0].contains("text.line_below"), "{said:?}");
}
