//! What's shown is as it would be if it had just been made.

use std::sync::atomic::{AtomicUsize, Ordering};

use guipui::component::{Cx, component};
use guipui::element::{Element, column, hscroll, input, list, row, scroll, text, uneven_list};
use guipui::event::Event;
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::paint::display::DrawCommand;
use guipui::style::{Float, Length};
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

#[test]
fn a_list_of_uneven_rows_can_become_empty() {
    let rows = |words: &'static [&'static str]| {
        uneven_list(words.len(), 20, move |place| text(words[place]).key(words[place])).key("list")
    };
    let mut ui: Ui<()> = Ui::new(ROOM, column().child(rows(&["one", "two"])));
    ui.layout();
    ui.set_root(column().child(rows(&[])));
    assert_eq!(ui.check(), Ok(()));
    assert_eq!(ui.rect_of("list").expect("there").height, 0.0);
}

#[test]
fn a_list_with_no_height_is_as_long_as_its_rows_turn_out_to_be() {
    let rows = uneven_list(4, 10, |place| column().height(30).key(format!("row {place}")));
    let mut ui: Ui<()> = Ui::new(ROOM, column().child(rows.key("list")));
    assert_eq!(ui.rect_of("list").expect("there").height, 120.0);
}

#[test]
fn a_list_in_what_scrolls_sideways_follows_its_first_row() {
    let page = |word: &'static str| {
        hscroll().child(list(3, 20, move |_| text(word)).key("list").width(Length::Fill(1.0)).height(60))
    };
    let mut ui: Ui<()> = Ui::new(ROOM, page("one"));
    ui.layout();
    ui.set_root(page("one two three"));
    assert_eq!(ui.check(), Ok(()));
}

fn sized(cx: &mut Cx, _: &()) -> Element<()> {
    let (place, size) = cx.measured("whole");
    column().width(Length::Fill(1.0)).height(20).place_in(&place).child(text(format!("{}", size.width)).key("words"))
}

#[test]
fn what_is_drawn_by_its_size_is_right_from_the_first_frame() {
    let mut ui: Ui<()> = Ui::new(ROOM, component(sized, ()));
    let words = |ui: &mut Ui<()>| ui.layout().find("words").and_then(|node| node.text().map(str::to_owned));
    assert_eq!(words(&mut ui).as_deref(), Some("400"));
    ui.resize(Size::new(250.0, 200.0));
    assert_eq!(words(&mut ui).as_deref(), Some("250"));
}

#[test]
fn the_menu_on_a_field_closes_when_it_becomes_something_else() {
    let mut ui: Ui<()> = Ui::new(ROOM, column().child(input("words").key("it")));
    ui.handle(Event::Secondary { position: Point::new(5.0, 5.0) });
    assert!(ui.rect_of("text-menu-Paste").is_some());
    ui.set_root(column().child(column().size(50, 50).key("it")));
    assert!(ui.rect_of("text-menu-Paste").is_none());
}

#[test]
fn what_floats_is_drawn_apart_from_what_it_came_from() {
    let float = || column().size(20, 20).background(Color::WHITE).float(Float::below());
    let page =
        |between: Option<Element<()>>| column().child(row().size(10, 10).opacity(0.5).child(float()).children(between));
    let faded = |page: Element<()>| {
        let list = Ui::new(ROOM, page).display_list();
        let within = list.iter().take_while(|command| !matches!(command, DrawCommand::Rect { .. }));
        within.fold(0, |depth, command| match command {
            DrawCommand::PushTransform { .. } | DrawCommand::PushLayer(_) => depth + 1,
            DrawCommand::PopTransform | DrawCommand::PopLayer => depth - 1,
            _ => depth,
        }) > 0
    };
    assert!(!faded(page(None)));
    assert!(!faded(page(Some(column()))));
}

#[test]
fn a_handler_is_the_last_one_given_though_nothing_else_changed() {
    let page = |told: u32| column().size(20, 20).key("one").on_press(told);
    let mut ui = Ui::new(ROOM, page(1));
    ui.layout();
    ui.set_root(page(2));
    assert_eq!(ui.activate_key("one").messages, [2]);
    ui.set_root(column().size(20, 20).key("one"));
    assert!(ui.layout().find("one").unwrap().handlers.is_none());
}

static RENDERS: AtomicUsize = AtomicUsize::new(0);

fn renders(cx: &mut Cx, _: &()) -> Element<()> {
    RENDERS.fetch_add(1, Ordering::Relaxed);
    let (place, _) = cx.measured("whole");
    column().width(50).height(30.5).place_in(&place)
}

#[test]
fn what_is_measured_stays_one_size_as_its_scrolled() {
    let page = scroll().key("page").fill().child(component(renders, ())).child(column().height(900));
    let mut ui: Ui<()> = Ui::new(ROOM, page);
    ui.set_pixel_snap(Some(1.0));
    ui.layout();
    let before = RENDERS.load(Ordering::Relaxed);
    for step in 1..60 {
        ui.scroll_to("page", f64::from(step) * 0.25);
        ui.layout();
    }
    assert_eq!(RENDERS.load(Ordering::Relaxed), before);
}
