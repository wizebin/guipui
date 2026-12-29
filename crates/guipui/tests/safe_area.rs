use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, scroll, stack, text};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::style::Float;
use guipui::ui::Ui;

const PHONE: Size = Size { width: 400.0, height: 800.0 };
const BARS: Insets = Insets { top: 50.0, right: 0.0, bottom: 30.0, left: 0.0 };
const KEYBOARD: f32 = 350.0;

fn page(cx: &mut Cx, _props: &()) -> Element<&'static str> {
    let (screen, safe) = (cx.screen(), cx.safe_area());
    let said = format!("{} {} {}", screen.height, safe.top, safe.bottom);
    column().key("page").fill().padding(safe).child(text(said).on_press("pressed"))
}

fn phone(root: Element<&'static str>) -> Ui<&'static str> {
    let mut ui = Ui::new(PHONE, root);
    ui.set_safe_area(BARS);
    ui
}

#[test]
fn an_interface_stays_clear_of_what_the_system_shows() {
    let mut ui = phone(component(page, ()));
    assert_eq!(ui.rect("page"), Rect::new(0.0, 50.0, 400.0, 720.0));
    assert_eq!(ui.visible_texts(), ["720 0 0"]);
    assert_eq!(ui.click(Point::new(20.0, 55.0)).messages, ["pressed"]);
    assert!(ui.click(Point::new(20.0, 10.0)).messages.is_empty());
    ui.set_safe_area(Insets::ZERO);
    assert_eq!(ui.rect("page"), Rect::new(0.0, 0.0, 400.0, 800.0));
}

#[test]
fn one_that_fills_the_edges_is_told_of_them() {
    let mut ui = phone(component(page, ()));
    ui.set_fills_edges(true);
    assert_eq!(ui.rect("page"), Rect::new(0.0, 0.0, 400.0, 800.0));
    assert_eq!(ui.visible_texts(), ["800 50 30"]);
    ui.set_keyboard(KEYBOARD);
    assert_eq!(ui.visible_texts(), ["450 50 0"]);
}

#[test]
fn what_floats_stays_clear_of_them_too() {
    let menu = stack().key("menu").size(100, 200).float(Float::below());
    let mut ui = phone(column().fill().child(stack().expand(1)).child(stack().size(50, 20).child(menu)));
    for fills_edges in [false, true] {
        ui.set_fills_edges(fills_edges);
        let menu = ui.rect("menu");
        assert!(menu.y >= 50.0 && menu.y + menu.height <= 770.0, "{menu:?}");
    }
}

#[test]
fn the_field_thats_typed_in_moves_out_from_under_the_keyboard() {
    let fields = (0..20).map(|place| input("").key(format!("field-{place}")).height(50));
    let mut ui = phone(scroll().fill().children(fields));
    ui.focus_key("field-13");
    let before = ui.rect("field-13");
    assert!(before.y + before.height > 450.0, "{before:?}");
    ui.set_keyboard(KEYBOARD);
    let after = ui.rect("field-13");
    assert!(after.y >= 50.0 && after.y + after.height <= 450.0, "{after:?}");
}

#[test]
fn a_clock_thats_a_column_in_a_corner_is_stayed_beside_and_not_under() {
    let size = Size::new(951.0, 669.0);
    let edges = Insets { top: 82.0, ..BARS };
    let told = |clock: Rect, fills: bool| {
        let mut ui = Ui::new(size, component(page, ()));
        ui.set_fills_edges(fills);
        ui.set_safe_area(edges);
        ui.set_covered(vec![Rect::new(clock.x + 18.0, 60.0, 37.0, 37.0), clock]);
        (ui.rect("page"), ui.visible_texts().remove(0))
    };
    let clock = Rect::new(867.0, 0.0, 84.0, 110.0);
    assert_eq!(told(clock, true).1, "669 8 30");
    assert_eq!(told(clock, false).0, Rect::new(0.0, 8.0, 867.0, 631.0));
    let recording = Rect { height: 177.0, ..clock };
    assert_eq!(told(clock, false), told(recording, false), "it stays put as the clock grows");
    let left = told(Rect { x: 0.0, ..clock }, false).0;
    assert_eq!((left.x, left.right()), (84.0, 951.0));
    let upright = Rect::new(530.0, 0.0, 139.0, 82.0);
    assert_eq!(told(upright, true).1, "669 82 30", "one that's wider than tall has a band to itself");
}

fn room(cx: &mut Cx, _props: &()) -> Element<&'static str> {
    let room = cx.safe_screen();
    text(format!("{} {}", room.width, room.height))
}

#[test]
fn the_room_to_lay_a_page_out_in_is_the_same_however_the_window_is_filled() {
    let mut ui = phone(component(room, ()));
    assert_eq!(ui.visible_texts(), ["400 720"]);
    ui.set_fills_edges(true);
    assert_eq!(ui.visible_texts(), ["400 720"]);
}
