use guipui::component::focus_key;
use guipui::element::row;
use guipui::event::Direction;
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;

#[test]
fn an_arrow_goes_outward_until_something_takes_it() {
    let inner =
        row().size(20, 20).key("inner").on_press("pressed").on_nav(|way| (way == Direction::Left).then_some("inner"));
    let other = row().size(20, 20).key("other").on_press("pressed");
    let holder = row().child(inner).child(other).on_nav(|way| (way == Direction::Up).then_some("holder"));
    let mut ui = Ui::new(Size::new(200.0, 100.0), row().child(holder));
    ui.focus_key("inner");
    assert_eq!(ui.nav(Direction::Left).messages, ["inner"]);
    assert_eq!(ui.nav(Direction::Up).messages, ["holder"]);
    assert!(ui.nav(Direction::Right).messages.is_empty());
    assert_eq!(ui.focused_key().as_deref(), Some("other"));
}

#[test]
fn a_focus_on_its_way_elsewhere_is_only_told_of_where_it_ends() {
    let place = |key: &'static str| {
        row().size(20, 20).key(key).focusable(true).on_focus(move |has| if has { key } else { "left" })
    };
    let mut ui =
        Ui::new(Size::new(200.0, 100.0), row().child(place("first").on_press(focus_key("last"))).child(place("last")));
    assert!(ui.click(Point::new(10.0, 10.0)).messages.is_empty());
    ui.display_list();
    assert_eq!(ui.tick(0.02), ["last"]);
}
