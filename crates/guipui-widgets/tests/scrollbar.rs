use guipui::component::Callback;
use guipui::element::{Element, row, spacer};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::{Axis, Point, Size};
use guipui::ui::Ui;
use guipui_widgets::scrollbar::{ScrollbarProps, scrollbar};

const MOUSE: PointerId = PointerId::MOUSE;

/// 200 high, over a billion rows of which 20 are in view.
fn page(offset: f64, content: f64) -> Element<f64> {
    let bar = scrollbar(ScrollbarProps {
        name: "bar".into(),
        axis: Axis::Vertical,
        offset,
        view: 20.0,
        content,
        on_scrolled: Callback::new(|offset: f64| offset),
    });
    row().size(100, 200).child(spacer()).child(bar)
}

fn press(ui: &mut Ui<f64>, y: f32) -> Vec<f64> {
    ui.handle(Event::PointerDown { pointer: MOUSE, position: Point::new(95.0, y), kind: PointerKind::Mouse }).messages
}

fn drag(ui: &mut Ui<f64>, y: f32) -> Vec<f64> {
    ui.handle(Event::PointerMove { pointer: MOUSE, position: Point::new(50.0, y), kind: PointerKind::Mouse }).messages
}

#[test]
fn the_thumb_is_dragged_and_the_track_pressed() {
    let mut ui = Ui::new(Size::new(100.0, 200.0), page(0.0, 1_000_000_020.0));
    assert!(press(&mut ui, 10.0).is_empty(), "the thumb is only taken hold of");
    assert_eq!(drag(&mut ui, 98.0), [500_000_000.0], "from where it was held, wherever the pointer strays");
    assert_eq!(drag(&mut ui, 900.0), [1_000_000_000.0]);
    ui.handle(Event::PointerUp { pointer: MOUSE, position: Point::new(50.0, 900.0) });
    assert!(drag(&mut ui, 40.0).is_empty());
    assert_eq!(press(&mut ui, 100.0), [500_000_000.0], "the middle of the thumb comes to the press");
}

#[test]
fn it_is_only_there_when_there_is_more() {
    let mut ui = Ui::new(Size::new(100.0, 200.0), page(0.0, 20.0));
    assert!(press(&mut ui, 100.0).is_empty());
    assert_eq!(ui.rect("bar").width, 12.0, "but its place is kept");
}
