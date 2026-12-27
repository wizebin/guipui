use guipui::component::Callback;
use guipui::element::{Element, column};
use guipui::geometry::Size;
use guipui::ui::Ui;
use guipui_widgets::code::{CodeEditorProps, Extras, code_editor};
use guipui_widgets::language::Language;

fn editor(source: &str) -> Element<String> {
    column().size(400, 300).child(code_editor(CodeEditorProps {
        name: "editor",
        label: "Source".into(),
        source: source.into(),
        language: Language::rust(),
        size: 12.0,
        extras: Extras::default(),
        plugins: Vec::new(),
        on_change: Callback::new(|text| text),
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
