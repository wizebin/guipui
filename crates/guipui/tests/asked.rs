use guipui::component::{Action, Cx, bring_into_view, component, copy_with, focus_key, scroll_to_row};
use guipui::element::{Element, column, input, list, row, scroll, text};
use guipui::geometry::{Insets, Point, Size};
use guipui::platform::MemoryClipboard;
use guipui::ui::Ui;

fn page(cx: &mut Cx, _: &()) -> Element<()> {
    let naming = cx.state("naming", || false);
    column()
        .size(300, 200)
        .child(row().size(300, 20).on_press((naming.set(true), focus_key("name"))).child(text("Rename")))
        .child(naming.get().then(|| input("").key("name").size(300, 20)))
}

#[test]
fn a_handler_focuses_what_it_is_about_to_show() {
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), component(page, ()));
    ui.click(Point::new(10.0, 10.0));
    assert!(ui.needs_frame());
    ui.display_list();
    assert_eq!(ui.focused_key().as_deref(), Some("name"));
}

fn pressed(action: Action<()>, held: Element<()>) -> Ui<()> {
    let button = row().size(300, 20).on_press(action);
    let mut ui = Ui::new(Size::new(300.0, 200.0), column().size(300, 200).child(button).child(held));
    ui.click(Point::new(10.0, 10.0));
    ui.display_list();
    ui
}

#[test]
fn a_handler_scrolls_to_a_row_or_whatever_has_a_key() {
    let rows = list(1000, 20, |place| text(place.to_string())).key("rows").height(100);
    assert_eq!(pressed(scroll_to_row("rows", 500), rows).scroll_offset("rows"), 9920.0);
    let part = |place: i32| row().size(300, 20).key(format!("part-{place}"));
    let parts = scroll().key("parts").height(100).children((0..50).map(part));
    let mut ui = pressed(bring_into_view("part-30"), parts);
    let shown = ui.rect("part-30");
    assert!(shown.y >= 20.0 && shown.bottom() <= 120.0, "{shown:?}");
}

#[test]
fn text_to_copy_is_only_made_once_it_is_copied() {
    let clipboard = MemoryClipboard::default();
    let button = row().size(300, 20).on_press(copy_with(|| "made".to_owned()));
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), column().size(300, 200).child(button));
    ui.set_platform(clipboard.clone());
    assert_eq!(clipboard.contents(), None);
    ui.click(Point::new(10.0, 10.0));
    assert_eq!(clipboard.contents().as_deref(), Some("made"));
    ui.clipboard().write_clipboard("by the application");
    assert_eq!(clipboard.contents().as_deref(), Some("by the application"));
}

#[test]
fn whats_brought_into_view_stays_clear_of_the_padding_that_the_rest_shows_through() {
    let part = |place: i32| row().size(300, 20).key(format!("part-{place}")).on_press(());
    let bar = Insets { bottom: 60.0, ..Insets::ZERO };
    let parts = scroll().key("parts").height(180).padding(bar).children((0..50).map(part));
    let mut ui = pressed(bring_into_view("part-30"), parts);
    let shown = ui.rect("part-30");
    assert!(shown.y >= 20.0 && shown.bottom() <= 140.0, "{shown:?}");
    assert_eq!(ui.key_at(Point::new(10.0, 170.0)).as_deref(), Some("part-32"), "others go on under it");
}
