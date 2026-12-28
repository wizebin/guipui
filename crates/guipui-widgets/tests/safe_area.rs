use guipui::element::{Element, column, stack, text};
use guipui::geometry::{Edge, Insets, Rect, Size};
use guipui::paint::Color;
use guipui::ui::Ui;
use guipui_widgets::safe_area::{safe_area, safe_edges};

const BARS: Insets = Insets { top: 50.0, right: 10.0, bottom: 30.0, left: 20.0 };

fn phone(root: Element<()>) -> Ui<()> {
    let mut ui = Ui::new(Size::new(400.0, 800.0), root);
    ui.set_fills_edges(true);
    ui.set_safe_area(BARS);
    ui
}

#[test]
fn a_heading_and_a_tab_bar_draw_under_the_bars() {
    let heading = safe_edges(&[Edge::Top], text("Heading").key("heading").height(40));
    let tabs = safe_edges(&[Edge::Bottom], text("Tabs").key("tabs").height(40));
    let page = column().fill().child(heading.key("top").background(Color::WHITE)).child(stack().expand(1));
    let mut ui = phone(page.child(tabs.key("bottom").background(Color::WHITE)));
    assert_eq!(ui.rect("top"), Rect::new(0.0, 0.0, 400.0, 90.0));
    assert_eq!(ui.rect("heading").y, 50.0);
    assert_eq!(ui.rect("bottom"), Rect::new(0.0, 730.0, 400.0, 70.0));
    ui.set_keyboard(300.0);
    assert_eq!(ui.rect("bottom"), Rect::new(0.0, 460.0, 400.0, 40.0));
}

#[test]
fn all_of_a_page_can_stay_clear_of_them() {
    let mut ui = phone(safe_area(stack().key("page").expand(1)).fill());
    assert_eq!(ui.rect("page"), Rect::new(20.0, 50.0, 370.0, 720.0));
}
