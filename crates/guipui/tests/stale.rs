//! What's shown is as it would be if it had just been made.

use guipui::element::{Element, column, input, list, row, scroll, text};
use guipui::geometry::Size;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

const ROOM: Size = Size::new(400.0, 200.0);

fn beside(word: &'static str) -> Element<()> {
    row().child(list(3, 20, move |_| text(word)).key("list")).child(text("after").key("after"))
}

#[test]
fn a_list_as_wide_as_its_rows_follows_them() {
    let mut ui = Ui::new(ROOM, beside("one"));
    ui.layout();
    for word in ["one two three four", "a", "four five"] {
        ui.set_root(beside(word));
        let mut fresh = Ui::new(ROOM, beside(word));
        assert_eq!(ui.rect_of("list"), fresh.rect_of("list"), "{word}");
        assert_eq!(ui.rect_of("after"), fresh.rect_of("after"), "{word}");
    }
}

#[test]
fn a_font_that_comes_late_is_measured_with() {
    let words = || row().child(text("Letters of some width").key("words"));
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    let mut ui: Ui<()> = Ui::new(ROOM, words()).with_measure(fonts.clone());
    let before = ui.rect_of("words");
    let family = fonts.load(include_bytes!("fonts/Anton-Regular.ttf").to_vec());
    fonts.prefer(&[&family]);
    assert!(ui.needs_frame(), "nothing else would have it drawn");
    let mut fresh: Ui<()> = Ui::new(ROOM, words()).with_measure(fonts);
    assert_ne!(before, fresh.rect_of("words"));
    assert_eq!(ui.rect_of("words"), fresh.rect_of("words"));
}

fn far_down(asks: bool) -> Element<()> {
    let rows = (0..40).map(|place| text(format!("{place}")).height(20));
    let field = asks.then(|| column().focus_scope().child(input("").key("field").autofocus()));
    scroll().key("scroll").height(200).children(rows).children(field)
}

#[test]
fn what_takes_the_focus_as_it_opens_is_in_view_at_once() {
    let mut ui = Ui::new(ROOM, far_down(false));
    ui.display_list();
    ui.set_root(far_down(true));
    let first = ui.display_list();
    assert_eq!(first, ui.display_list());
    let field = ui.rect_of("field").expect("there");
    assert!(field.bottom() <= ROOM.height, "{field:?}");
}

#[test]
fn a_row_is_let_go_of_with_the_focus() {
    let rows =
        || list(1_000, 20, |place| row().on_press(()).key(format!("row {place}")).child(text(format!("{place}"))));
    let mut ui = Ui::new(ROOM, column().fill().child(rows().key("list").expand(1)));
    let first = ui.layout().find("row 0").map(|node| node.id);
    ui.set_focus(first);
    ui.scroll_to("list", 4_000.0);
    assert!(ui.rect_of("row 0").is_some(), "it has the focus");
    ui.set_focus(None);
    assert!(ui.rect_of("row 0").is_none());
}
