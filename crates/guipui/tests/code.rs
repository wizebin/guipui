use guipui::component::{Cx, component};
use guipui::element::{Code, Element, column, hscroll, input, scroll};
use guipui::event::{Event, Key, Modifiers};
use guipui::geometry::Size;
use guipui::ui::{Options, Ui};

const LINES: &str =
    concat!("line\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n", "line\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n");
const COMMAND: Modifiers =
    Modifiers { meta: cfg!(target_os = "macos"), control: cfg!(not(target_os = "macos")), ..Modifiers::NONE };
const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };

fn page(cx: &mut Cx, start: &&'static str) -> Element<()> {
    let words = cx.state("words", || (*start).to_owned());
    let write = words.setter();
    let field = input(words.get()).key("code").code(Code::default()).on_change(move |text| write.set(text.to_owned()));
    let view = scroll().key("down").size(200, 100).child(hscroll().key("across").child(field.shrink(0)));
    column().child(view).child(column().key("next").size(20, 20).focusable(true))
}

fn ui(start: &'static str) -> Ui<()> {
    let options = Options { tab_moves_focus: true, ..Options::default() };
    let mut ui = Ui::new(Size::new(400.0, 400.0), component(page, start)).with_options(options);
    ui.focus_key("code");
    ui
}

fn said(ui: &mut Ui<()>) -> String {
    let id = ui.layout().find("code").unwrap().id;
    ui.text_layout(id).unwrap().text
}

fn press(ui: &mut Ui<()>, key: Key, modifiers: Modifiers) {
    ui.set_modifiers(modifiers);
    ui.handle(Event::Key(key));
    ui.set_modifiers(Modifiers::NONE);
}

fn write(ui: &mut Ui<()>, words: &str) {
    words.chars().for_each(|letter| drop(ui.handle(Event::Text(letter.to_string()))));
}

#[test]
fn a_new_line_starts_where_it_should() {
    let mut ui = ui("fn main() {");
    press(&mut ui, Key::Enter, Modifiers::NONE);
    write(&mut ui, "go();");
    press(&mut ui, Key::Enter, Modifiers::NONE);
    write(&mut ui, "}");
    assert_eq!(said(&mut ui), "fn main() {\n    go();\n}");
    press(&mut ui, Key::Character('z'), COMMAND);
    assert_eq!(said(&mut ui), "fn main() {\n    go();\n    ");
    press(&mut ui, Key::Backspace, Modifiers::NONE);
    assert_eq!(said(&mut ui), "fn main() {\n    go();\n");
}

#[test]
fn a_page_s_own_field_types_the_same() {
    let mut ui = ui("if on {");
    ui.type_over(7, 7, "\n", 8, 8);
    assert_eq!(said(&mut ui), "if on {\n    ");
    ui.type_over(12, 12, "}", 13, 13);
    assert_eq!(said(&mut ui), "if on {\n}");
    ui.type_over(9, 9, ";", 10, 10);
    assert_eq!(said(&mut ui), "if on {\n};");
}

#[test]
fn tab_moves_lines_in_and_out() {
    let mut ui = ui("one\n\ntwo");
    press(&mut ui, Key::Tab, Modifiers::NONE);
    assert_eq!(said(&mut ui), "one\n\ntwo ", "up to the next indent");
    press(&mut ui, Key::Character('a'), COMMAND);
    press(&mut ui, Key::Tab, Modifiers::NONE);
    assert_eq!(said(&mut ui), "    one\n\n    two ");
    assert_eq!(ui.selection().as_deref(), Some("one\n\n    two "), "what was selected still is");
    press(&mut ui, Key::Tab, SHIFT);
    press(&mut ui, Key::Tab, SHIFT);
    assert_eq!(said(&mut ui), "one\n\ntwo ");
}

#[test]
fn lines_are_made_comments_and_back() {
    let start = "if on {\n    go();\n\n}";
    let mut ui = ui(start);
    press(&mut ui, Key::Character('a'), COMMAND);
    press(&mut ui, Key::Character('/'), COMMAND);
    assert_eq!(said(&mut ui), "// if on {\n//     go();\n\n// }");
    press(&mut ui, Key::Character('/'), COMMAND);
    assert_eq!(said(&mut ui), start);
}

#[test]
fn every_cursor_does_it() {
    let mut ui = ui("a\na");
    press(&mut ui, Key::Character('d'), COMMAND);
    press(&mut ui, Key::Character('d'), COMMAND);
    press(&mut ui, Key::Right, Modifiers::NONE);
    write(&mut ui, " {");
    press(&mut ui, Key::Enter, Modifiers::NONE);
    write(&mut ui, "b");
    assert_eq!(said(&mut ui), "a {\n    b\na {\n    b");
}

#[test]
fn escape_lets_tab_leave() {
    let mut ui = ui("one");
    let next = ui.layout().find("next").unwrap().id;
    press(&mut ui, Key::Tab, Modifiers::NONE);
    assert_ne!(ui.focused(), Some(next));
    press(&mut ui, Key::Escape, Modifiers::NONE);
    press(&mut ui, Key::Tab, COMMAND);
    assert_ne!(ui.focused(), Some(next), "that switches applications or tabs");
    press(&mut ui, Key::Escape, Modifiers::NONE);
    press(&mut ui, Key::Tab, Modifiers::NONE);
    assert_eq!(ui.focused(), Some(next));
}

#[test]
fn it_scrolls_to_where_it_is_typed_in() {
    let mut ui = ui(LINES);
    ui.display_list();
    assert_eq!(ui.scroll_offset("down"), 0.0);
    write(&mut ui, "end");
    ui.display_list();
    assert!(ui.scroll_offset("down") > 200.0, "{}", ui.scroll_offset("down"));
    write(&mut ui, &"long ".repeat(40));
    ui.display_list();
    assert!(ui.scroll_offset("across") > 200.0, "{}", ui.scroll_offset("across"));
    let (key, held) = if cfg!(target_os = "macos") { (Key::Left, COMMAND) } else { (Key::Home, Modifiers::NONE) };
    press(&mut ui, key, held);
    ui.display_list();
    assert_eq!(ui.scroll_offset("across"), 0.0);
}
