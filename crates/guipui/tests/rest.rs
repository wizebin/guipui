use guipui::element::{Element, column, row, text};
use guipui::geometry::Size;
use guipui::ui::Ui;

fn page(choosing: bool) -> Element<()> {
    let choose = row().key("choose").size(100, 40).focusable(true).on_press(()).on_focus(|_| None::<()>);
    column().child(choosing.then_some(choose)).child(text("Folders"))
}

#[test]
fn it_rests_after_what_had_the_focus_and_the_pointer_goes_away() {
    let mut ui = Ui::new(Size::new(300.0, 200.0), page(true));
    ui.click_key("choose");
    ui.run(1.0);
    ui.display_list();
    assert!(!ui.needs_frame(), "while it's there");
    ui.set_root(page(false));
    ui.run(1.0);
    ui.display_list();
    assert!(!ui.needs_frame(), "once it has gone");
}
