use guipui::access::{AccessAction, Role};
use guipui::element::{Element, column, input, text};
use guipui::event::{Event, Key, Modifiers};
use guipui::geometry::{Point, Size};
use guipui::platform::MemoryClipboard;
use guipui::style::Align;
use guipui::text::menu::TextMenu;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Typed(String),
    Focused(bool),
    Asked,
}

struct App {
    ui: Ui<Msg>,
    words: String,
    held: MemoryClipboard,
}

fn view(words: &str) -> Element<Msg> {
    column()
        .child(
            input(words)
                .key("field")
                .width(300)
                .height(30)
                .on_change(|typed: &str| Msg::Typed(typed.to_owned()))
                .on_focus(Msg::Focused),
        )
        .child(input("secret").password().key("password").width(300).height(30).on_change(|_: &str| Msg::Asked))
        .child(text("one two three").key("label").align_x(Align::Start).selectable())
        .child(column().on_context(|_| Msg::Asked).child(text("a cell").key("cell").selectable()))
}

fn app(words: &str) -> App {
    let held = MemoryClipboard::default();
    let mut ui = Ui::new(Size::new(400.0, 400.0), view(words));
    ui.set_platform(held.clone());
    App { ui, words: words.to_owned(), held }
}

impl App {
    fn heard(&mut self, messages: Vec<Msg>) -> Vec<Msg> {
        for message in &messages {
            if let Msg::Typed(words) = message {
                self.words = words.clone();
                self.ui.set_root(view(words));
            }
        }
        messages
    }

    fn right_click(&mut self, key: &str) -> Vec<Msg> {
        let position = self.ui.point_on(key);
        let messages = self.ui.handle(Event::Secondary { position }).messages;
        self.heard(messages)
    }

    fn choose(&mut self, title: &str) -> Vec<Msg> {
        let messages = self.ui.click_key(&format!("text-menu-{title}")).messages;
        self.heard(messages)
    }

    fn usable(&mut self) -> Vec<String> {
        let items = self.ui.access_tree().into_iter().filter(|node| node.role == Role::MenuItem && !node.disabled);
        items.map(|node| node.name).collect()
    }

    fn is_open(&mut self) -> bool {
        self.ui.access_tree().iter().any(|node| node.role == Role::Menu)
    }
}

#[test]
fn a_right_click_on_a_field_edits_it() {
    let mut app = app("hello");
    app.right_click("field");
    app.choose("Select all");
    assert!(!app.is_open());
    assert_eq!(app.ui.selection().as_deref(), Some("hello"));
    app.right_click("field");
    assert_eq!(app.usable(), ["Cut", "Copy", "Paste", "Select all"]);
    app.choose("Cut");
    assert_eq!((app.words.as_str(), app.held.contents().as_deref()), ("", Some("hello")));
    app.right_click("field");
    app.choose("Paste");
    app.right_click("field");
    app.choose("Undo");
    assert_eq!(app.words, "");
    app.right_click("field");
    app.choose("Redo");
    assert_eq!(app.words, "hello");
}

#[test]
fn a_field_with_its_menu_open_is_not_left() {
    let mut app = app("hello");
    assert_eq!(app.right_click("field"), [Msg::Focused(true)]);
    assert_eq!(app.ui.handle(Event::Back).messages, []);
    assert!(!app.is_open());
    assert_eq!(app.ui.focused_key().as_deref(), Some("field"));
    app.right_click("field");
    app.ui.click(Point::new(390.0, 390.0));
    assert!(!app.is_open());
}

#[test]
fn a_password_can_be_pasted_but_not_copied() {
    let mut app = app("");
    app.right_click("password");
    app.choose("Select all");
    app.right_click("password");
    assert_eq!(app.usable(), ["Paste", "Select all"]);
}

#[test]
fn selectable_text_can_be_copied() {
    let mut app = app("");
    app.right_click("label");
    assert_eq!(app.usable(), ["Copy", "Select all"]);
    app.choose("Copy");
    assert_eq!(app.held.contents().as_deref(), Some("two"), "the word under the pointer");
    app.right_click("label");
    app.choose("Select all");
    app.right_click("label");
    app.choose("Copy");
    assert_eq!(app.held.contents().as_deref(), Some("one two three"));
}

#[test]
fn the_menu_opens_from_the_keyboard_and_for_a_screen_reader() {
    let mut app = app("hello");
    app.ui.focus_key("field");
    app.ui.handle(Event::Menu);
    assert!(app.is_open());
    app.ui.handle(Event::Activate);
    app.ui.handle(Event::Modifiers(Modifiers { control: true, ..Modifiers::NONE }));
    app.ui.handle(Event::Key(Key::Character('c')));
    let label = app.ui.layout().find("label").unwrap().id;
    app.ui.perform(label, &AccessAction::OpenMenu).unwrap();
    app.choose("Copy");
    assert_eq!(app.held.contents().as_deref(), Some("one two three"));
}

#[test]
fn the_application_can_have_its_own_or_none() {
    let mut app = app("hello");
    assert_eq!(app.right_click("cell"), [Msg::Asked], "what the text is in has a menu");
    app.ui.set_text_menu(Some(|menu: &TextMenu| text(format!("{} things", menu.items.len())).key("mine")));
    app.right_click("field");
    assert!(app.ui.find("mine").is_some());
    app.ui.set_text_menu(None::<fn(&TextMenu) -> Element<Msg>>);
    app.right_click("label");
    assert!(app.ui.find("mine").is_none() && !app.is_open());
}
