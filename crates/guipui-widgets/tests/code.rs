use guipui::component::Callback;
use guipui::element::{Element, column};
use guipui::event::{Key, Shortcut};
use guipui::geometry::Size;
use guipui::ui::Ui;
use guipui_widgets::code::{CodeEditorProps, Extras, code_editor};
use guipui_widgets::language::Language;

fn editor(source: &str) -> Element<String> {
    submitting(source, None)
}

fn submitting(source: &str, on_submit: Option<Callback<String, String>>) -> Element<String> {
    column().size(400, 300).child(code_editor(CodeEditorProps {
        name: "editor".into(),
        label: "Source".into(),
        source: source.into(),
        language: Language::rust(),
        size: 12.0,
        extras: Extras::default(),
        plugins: Vec::new(),
        on_change: Callback::new(|text| text),
        on_submit,
    }))
}

#[test]
fn it_can_be_pressed_anywhere_and_typed_in() {
    let mut ui = Ui::new(Size::new(400.0, 300.0), editor("one"));
    let field = ui.rect("editor");
    assert!(field.right() > 399.0 && field.height > 270.0, "{field:?} fills it");
    ui.click_key("editor");
    assert_eq!(ui.type_text("!").messages, ["one!"]);
    let long = "one two three ".repeat(20);
    ui.set_root(editor(&long));
    assert!(ui.rect("editor").width > 800.0, "it's as wide as its lines");
    assert!(ui.visible_texts().contains(&"1".to_owned()), "{:?}", ui.visible_texts());
}

#[test]
fn it_submits_only_when_asked_to() {
    let held = Shortcut::main(Key::Enter);
    let mut ui = Ui::new(Size::new(400.0, 300.0), editor("one"));
    ui.focus_key("editor");
    assert_eq!(ui.press_shortcut(&held).messages, ["one\n"]);

    let sent = Callback::new(|text| format!("sent {text}"));
    let mut ui = Ui::new(Size::new(400.0, 300.0), submitting("one", Some(sent)));
    ui.focus_key("editor");
    assert_eq!(ui.press_shortcut(&held).messages, ["sent one"]);
    assert_eq!(ui.press(Key::Enter).messages, ["one\n"]);
}
