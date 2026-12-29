use guipui::element::{column, input};
use guipui::geometry::Size;
use guipui::platform::Keyboard;
use guipui::ui::Ui;

#[test]
fn a_keyboard_is_told_what_to_leave_as_its_typed() {
    let fields = [("name", input("Ada")), ("code", input("jbsw").verbatim()), ("secret", input("x").password())];
    let fields = fields.map(|(key, field)| field.key(key).size(100, 20).on_change(|_: &str| ()));
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 200.0), column().children(fields));
    let mut told = |key: &str| {
        ui.click_key(key);
        ui.typing().unwrap().verbatim
    };
    assert_eq!([told("name"), told("code"), told("secret")], [false, true, true]);
}

#[test]
fn a_keyboard_for_numbers_corrects_nothing() {
    let field = input("5").key("points").keyboard(Keyboard::Number).size(100, 20).on_change(|_: &str| ());
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 200.0), field);
    ui.click_key("points");
    let typing = ui.typing().unwrap();
    assert_eq!((typing.keyboard, typing.verbatim), (Keyboard::Number, true));
}
