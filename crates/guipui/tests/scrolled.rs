use guipui::element::{Element, column, grid, list, row};
use guipui::event::{Event, Modifiers};
use guipui::geometry::{Axis, Point, Size};
use guipui::tracks::Tracks;
use guipui::ui::Ui;
use guipui::ui::layout::ScrollInfo;

type Told = (Axis, f64, f64);

fn told(info: &ScrollInfo) -> Told {
    (info.axis, info.offset, info.max_offset())
}

fn sheet() -> Ui<Told> {
    let cells = grid(Tracks::uniform(100, 20.0), Tracks::uniform(10, 50.0), |_, _| row());
    Ui::new(Size::new(200.0, 100.0), cells.key("sheet").on_scrolled(told))
}

#[test]
fn what_has_scrolled_says_so_however_it_came_about() {
    let page = |count: usize| -> Element<Told> { list(count, 20, |_| row()).key("list").on_scrolled(told) };
    let mut ui = Ui::new(Size::new(200.0, 100.0), column().fill().child(page(10).expand(1)));
    assert_eq!(ui.tick(0.02), [(Axis::Vertical, 0.0, 100.0)]);
    assert!(ui.tick(0.02).is_empty());
    assert_eq!(ui.scroll_by(Point::new(20.0, 20.0), 30.0).messages, [(Axis::Vertical, 30.0, 100.0)]);
    ui.scroll_to("list", 50.0);
    assert_eq!(ui.tick(0.02), [(Axis::Vertical, 50.0, 100.0)]);
    ui.set_root(column().fill().child(page(20).expand(1)));
    assert_eq!(ui.tick(0.02), [(Axis::Vertical, 50.0, 300.0)], "there's more of it");
}

#[test]
fn a_grid_is_scrolled_and_asked_about_each_way() {
    let mut ui = sheet();
    ui.tick(0.02);
    ui.scroll_to_axis("sheet", Axis::Horizontal, 120.0);
    assert_eq!(ui.tick(0.02), [(Axis::Horizontal, 120.0, 300.0)]);
    assert_eq!(ui.scroll_of_axis("sheet", Axis::Horizontal).map(|info| info.offset), Some(120.0));
    assert_eq!(ui.scroll_of("sheet").map(|info| info.offset), Some(0.0));
}

#[test]
fn shift_turns_a_wheel_sideways() {
    let mut ui = sheet();
    ui.tick(0.02);
    ui.handle(Event::Modifiers(Modifiers { shift: true, ..Modifiers::NONE }));
    let turned = ui.handle(Event::Notch { position: Point::new(20.0, 20.0), delta: Point::new(0.0, 40.0) });
    assert_eq!(turned.messages, [(Axis::Horizontal, 40.0, 300.0)]);
}
