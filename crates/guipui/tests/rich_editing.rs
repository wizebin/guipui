use guipui::access::{AccessAction, Role};
use guipui::component::{Cx, component};
use guipui::element::{Element, Replaced, TextEntry, column, rich_input, row};
use guipui::event::{Event, Key, Modifiers};
use guipui::geometry::{Rect, Size};
use guipui::text::commands::{Motion, TextCommand};
use guipui::text::rich::{Restyle, RichText, Selected, TextStyle};
use guipui::ui::Ui;

fn bold() -> TextStyle {
    TextStyle::new().bold()
}

struct App {
    words: RichText,
    selected: Selected,
    ui: Ui<Msg>,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Became(RichText),
    Selected(Selected),
}

fn page(words: &RichText) -> Element<Msg> {
    let field = rich_input(words).key("field").autofocus();
    let field = field
        .on_rich_change(|words: &RichText| Msg::Became(words.clone()))
        .on_selection(|now: &Selected| Msg::Selected(now.clone()));
    let strong = row().key("strong").size(20, 20).on_press(Restyle::Toggle(bold())).focusable(false);
    column().focus_scope().child(field).child(strong)
}

impl App {
    fn new(words: RichText) -> App {
        let ui = Ui::new(Size::new(300.0, 200.0), page(&words));
        App { words, selected: Selected::default(), ui }
    }

    fn hear(&mut self, messages: Vec<Msg>) {
        for message in messages {
            match message {
                Msg::Became(words) => self.words = words,
                Msg::Selected(selected) => self.selected = selected,
            }
        }
        self.ui.set_root(page(&self.words));
    }

    fn write(&mut self, text: &str) {
        for letter in text.chars() {
            let messages = self.ui.handle(Event::Text(letter.to_string())).messages;
            self.hear(messages);
        }
    }

    fn run(&mut self, command: TextCommand) {
        let messages = self.ui.run_text_command(command).messages;
        self.hear(messages);
    }

    fn select_back(&mut self, letters: usize) {
        (0..letters).for_each(|_| self.run(TextCommand::Select(Motion::Left)));
    }

    fn bold_words(&self) -> Vec<&str> {
        let spans = self.words.spans().iter().filter(|span| span.style.weight == Some(700));
        spans.map(|span| &self.words.text()[span.part.clone()]).collect()
    }
}

#[test]
fn a_button_restyles_what_is_selected_and_leaves_it_selected() {
    let mut app = App::new("one two".into());
    app.run(TextCommand::Move(Motion::End));
    app.select_back(3);
    let button = app.ui.layout().find("strong").expect("it's there").rect.center();
    let messages = app.ui.click(button).messages;
    app.hear(messages);
    assert_eq!(app.bold_words(), ["two"]);
    assert_eq!(app.ui.selection().as_deref(), Some("two"));
    assert_eq!(app.selected.style(&app.words), bold());
    let messages = app.ui.click(button).messages;
    app.hear(messages);
    assert!(app.bold_words().is_empty(), "again takes it away");
}

#[test]
fn toggling_looks_at_everything_selected() {
    let mut app = App::new(RichText::from("one ").styled("two", bold()));
    app.run(TextCommand::SelectAll);
    app.run(TextCommand::Bold);
    assert_eq!(app.bold_words(), ["one two"], "some of it wasn't yet");
    app.run(TextCommand::Bold);
    assert!(app.bold_words().is_empty());
}

#[test]
fn with_nothing_selected_a_style_is_for_what_is_typed_next() {
    let mut app = App::new("a ".into());
    app.run(TextCommand::Move(Motion::End));
    app.run(TextCommand::Bold);
    app.write("bc");
    assert_eq!((app.words.text(), app.bold_words()), ("a bc", vec!["bc"]));
    app.run(TextCommand::Bold);
    app.write(" d");
    assert_eq!((app.words.text(), app.bold_words()), ("a bc d", vec!["bc"]));
    app.run(TextCommand::Bold);
    app.run(TextCommand::Move(Motion::Left));
    app.write("e");
    assert_eq!(app.bold_words(), ["bc"], "moving away forgets it");
}

#[test]
fn undoing_brings_styles_back_too() {
    let mut app = App::new(RichText::from("one ").styled("two", bold()));
    let before = app.words.clone();
    app.run(TextCommand::SelectAll);
    app.run(TextCommand::Delete(Motion::Left));
    assert_eq!(app.words.text(), "");
    app.run(TextCommand::Undo);
    assert_eq!(app.words, before);
    app.run(TextCommand::SelectAll);
    app.run(TextCommand::Italic);
    assert!(app.words != before);
    app.run(TextCommand::Undo);
    assert_eq!(app.words, before, "a change of style alone is a step");
    app.run(TextCommand::Redo);
    assert_eq!(app.words.style_of(0..7).italic, Some(true));
}

#[test]
fn the_usual_keys_restyle_only_a_field_with_styles() {
    let mut app = App::new("word".into());
    app.run(TextCommand::SelectAll);
    let shortcut = TextCommand::Bold.shortcuts()[0];
    let messages = app.ui.press_shortcut(&shortcut).messages;
    app.hear(messages);
    assert_eq!(app.bold_words(), ["word"]);
}

#[test]
fn every_cursor_keeps_its_own_styles() {
    let mut app = App::new(RichText::from("fish ").styled("fish", bold()).and(" fish"));
    app.run(TextCommand::Move(Motion::Start));
    app.run(TextCommand::SelectMatches);
    app.write("cat");
    assert_eq!((app.words.text(), app.bold_words()), ("cat cat cat", vec!["cat"]));
}

fn editor(cx: &mut Cx, _: &()) -> Element<String> {
    let written = cx.state("written", || "ab".to_owned());
    let (add, change) = (written.setter(), written.setter());
    let composing = cx.state("composing", String::new);
    let compose = composing.setter();
    let entry = TextEntry {
        text: written.get().as_str().into(),
        anchor: written.get().len(),
        caret: written.get().len(),
        caret_area: Rect::new(12.0, 3.0, 1.0, 16.0),
        ..TextEntry::default()
    };
    let (typed, replaced) = (written.get().clone(), written.get().clone());
    column()
        .key("editor")
        .autofocus()
        .size(100, 40)
        .hint(composing.get().clone())
        .text_entry(entry)
        .on_compose(move |text| compose.set(text.to_owned()))
        .on_replace(move |what: &Replaced| {
            let mut text = replaced.clone();
            text.replace_range(what.part.clone(), &what.with);
            change.set(text)
        })
        .on_key(move |key| (key == Key::Backspace).then(|| typed.clone()))
        .on_context(move |_| add.set(String::new()))
}

#[test]
fn an_editor_of_the_apps_own_is_somewhere_to_type() {
    let page = column().focus_scope().pad(10).child(component(editor, ()));
    let mut ui: Ui<String> = Ui::new(Size::new(200.0, 100.0), page);
    let typing = ui.typing().expect("a phone shows its keyboard");
    assert_eq!((typing.text.as_str(), typing.caret), ("ab", 2));
    assert_eq!(ui.caret_area(), Some(Rect::new(22.0, 13.0, 1.0, 16.0)));
    assert!(ui.text_input_area().is_some());
    assert!(ui.handle(Event::Compose("k".to_owned())).consumed);
    ui.type_over(1, 2, "cd", 3, 3);
    assert_eq!(ui.typing().expect("still").text, "acd");
    let node = ui.access_tree().into_iter().find(|node| node.role == Role::TextInput).expect("it's a field");
    assert_eq!((node.text.as_deref(), node.editable, node.description.as_deref()), (Some("acd"), true, Some("k")));
    ui.perform(node.id, &AccessAction::SetText("new".to_owned())).expect("it can be written");
    assert_eq!(ui.typing().expect("still").text, "new");
    ui.handle(Event::Modifiers(Modifiers::NONE));
    assert_eq!(ui.press(Key::Backspace).messages, ["new"], "keys still reach it");
}
