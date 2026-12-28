use std::sync::Arc;

use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, text};
use guipui::event::Key;
use guipui::geometry::{Edge, Point, Size};
use guipui::ui::Ui;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::drawer::{DrawerProps, drawer};
use guipui_widgets::theme::theme;

fn page(cx: &mut Cx, (edge, stubborn): &(Edge, bool)) -> Element<()> {
    let theme = theme(cx);
    let open = cx.state("open", || false);
    let props = DrawerProps {
        name: "drawer".into(),
        label: Arc::from("Places"),
        edge: *edge,
        open: *open.get(),
        size: 200.0,
        on_change: if *stubborn { Callback::new(|_| ()) } else { open.setter().into() },
    };
    let places = column().child(button(&theme, "Home", Tone::Plain).key("home"));
    let body = column().fill().child(button(&theme, "Open", Tone::Plain).key("open").on_press(open.set(true)));
    drawer(props, places, body.child(text(format!("open: {}", open.get()))))
}

fn ui(edge: Edge, stubborn: bool) -> Ui<()> {
    let mut ui = Ui::new(Size::new(400.0, 400.0), component(page, (edge, stubborn)));
    ui.run(0.1);
    ui
}

fn swipe(ui: &mut Ui<()>, from: (f32, f32), to: (f32, f32), frames: usize) {
    let _ = ui.drag(Point::new(from.0, from.1), Point::new(to.0, to.1), frames);
}

fn is_open(ui: &mut Ui<()>) -> bool {
    ui.run(1.5);
    let open = ui.visible_texts().contains(&"open: true".to_owned());
    assert_eq!(ui.find("drawer").is_some(), open, "it's only there while it's open");
    open
}

#[test]
fn a_button_opens_it_and_escape_or_outside_closes_it() {
    let mut ui = ui(Edge::Left, false);
    ui.click_key("open");
    assert!(ui.find("drawer").is_some());
    assert!(is_open(&mut ui));
    assert_eq!(ui.key_at(Point::new(10.0, 300.0)).as_deref(), Some("drawer"));
    ui.press(Key::Escape);
    assert!(ui.find("drawer").is_some(), "it slides away first");
    assert!(!is_open(&mut ui));
    ui.click_key("open");
    assert!(is_open(&mut ui));
    ui.click(Point::new(390.0, 390.0));
    assert!(!is_open(&mut ui));
}

#[test]
fn a_finger_pulls_it_from_each_edge_and_pushes_it_back() {
    let sides = [
        (Edge::Left, (5.0, 200.0), (180.0, 200.0)),
        (Edge::Right, (395.0, 200.0), (220.0, 200.0)),
        (Edge::Top, (200.0, 5.0), (200.0, 180.0)),
        (Edge::Bottom, (200.0, 395.0), (200.0, 220.0)),
    ];
    for (edge, outside, inside) in sides {
        let mut ui = ui(edge, false);
        swipe(&mut ui, outside, inside, 20);
        assert!(is_open(&mut ui), "{edge:?}");
        swipe(&mut ui, inside, outside, 20);
        assert!(!is_open(&mut ui), "{edge:?}");
    }
}

#[test]
fn how_fast_it_goes_counts_as_well_as_how_far() {
    let mut ui = ui(Edge::Left, false);
    swipe(&mut ui, (5.0, 200.0), (55.0, 200.0), 60);
    assert!(!is_open(&mut ui), "a slow, short pull falls back");
    swipe(&mut ui, (5.0, 200.0), (55.0, 200.0), 3);
    assert!(is_open(&mut ui), "a flick carries on");
}

#[test]
fn one_that_may_not_open_goes_back() {
    let mut ui = ui(Edge::Left, true);
    swipe(&mut ui, (5.0, 200.0), (190.0, 200.0), 10);
    assert!(!is_open(&mut ui));
}
