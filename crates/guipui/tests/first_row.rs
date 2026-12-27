use guipui::component::{Cx, component};
use guipui::element::{Element, column, list, row, text};
use guipui::event::Event;
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;

fn counted(cx: &mut Cx, place: &usize) -> Element<()> {
    let count = cx.state("count", || 0u32);
    let add = count.update(|count| *count += 1);
    row().key(format!("row{place}")).height(20).focusable(true).on_press(add).child(text(format!("{}", count.get())))
}

fn root() -> Element<()> {
    row().child(
        column().height(100).child(list(100, 20, |place| component(counted, place).key(format!("{place}"))).expand(1)),
    )
}

#[test]
fn a_first_row_keeps_its_focus_and_state_as_the_list_is_measured() {
    let mut ui = Ui::new(Size::new(300.0, 100.0), root());
    assert!(ui.focus_key("row0"));
    ui.handle(Event::Activate);
    for width in [310.0, 320.0] {
        ui.set_root(root());
        ui.resize(Size::new(width, 100.0));
        assert_eq!(ui.focused_key().as_deref(), Some("row0"));
        assert!(ui.layout().nodes.iter().any(|node| node.text() == Some("1")), "its state went");
    }
}

#[test]
fn a_first_row_has_the_focus_again_once_it_is_scrolled_back_to() {
    let mut ui = Ui::new(Size::new(300.0, 100.0), root());
    assert!(ui.focus_key("row0"));
    for amount in [600.0, 100.0, -900.0] {
        ui.handle(Event::Scroll { position: Point::new(1.0, 50.0), delta: Point::new(0.0, amount) });
        ui.set_root(root());
        ui.resize(Size::new(ui.size().width + 1.0, 100.0));
        ui.layout();
    }
    assert_eq!(ui.focused_key().as_deref(), Some("row0"));
}
