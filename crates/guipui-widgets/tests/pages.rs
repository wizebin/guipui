use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, row, scroll, stack, text};
use guipui::geometry::{Point, Size};
use guipui::paint::Transform;
use guipui::ui::Ui;
use guipui_widgets::pages::{PagesProps, pages};

const NAMES: [&str; 4] = ["one", "two", "three", "four"];

fn tabbed(cx: &mut Cx, stubborn: &bool) -> Element<()> {
    let open = cx.state("open", || 0usize);
    let on_change = if *stubborn { Callback::new(|_| ()) } else { open.setter().into() };
    let pages = pages(cx, PagesProps::new(*open.get(), NAMES.len(), on_change));
    let made = NAMES.iter().enumerate().filter(|(place, _)| pages.is_near(*place)).map(|(place, name)| {
        let inside = column().height(900).child(row().key(format!("in-{name}")).size(50, 50).on_press(open.set(3)));
        pages.page(place, scroll().key(*name).fill().child(inside))
    });
    let marker = row().key("marker").size(100, 4).on_press(open.set(0)).motion(
        pages.along().motion(|along| Transform { translate: Point::new(along * 100.0, 0.0), ..Transform::default() }),
    );
    let bar =
        row().children(NAMES.iter().enumerate().map(|(place, name)| {
            row().key(format!("tab-{name}")).size(100, 40).role(Role::Tab).on_press(open.set(place))
        }));
    column()
        .fill()
        .child(pages.swiped(stack().expand(1)).children(made))
        .child(marker)
        .child(bar)
        .child(text(format!("open: {}", open.get())))
}

fn ui(stubborn: bool) -> Ui<()> {
    let mut ui = Ui::new(Size::new(400.0, 600.0), component(tabbed, stubborn));
    ui.run(0.1);
    ui
}

/// The page in the middle, and which tab the marker is under.
fn seen(ui: &mut Ui<()>) -> (String, usize) {
    ui.run(2.0);
    let marker = ui.rect("marker").y + 2.0;
    let marked =
        (0..4).find(|place| ui.key_at(Point::new(*place as f32 * 100.0 + 50.0, marker)).as_deref() == Some("marker"));
    (ui.key_at(Point::new(200.0, 300.0)).expect("a page"), marked.expect("a marker"))
}

fn swipe(ui: &mut Ui<()>, from: f32, to: f32, frames: usize) {
    let _ = ui.drag(Point::new(from, 300.0), Point::new(to, 300.0), frames);
}

#[test]
fn a_finger_goes_to_the_next_page_and_the_marker_with_it() {
    let mut ui = ui(false);
    swipe(&mut ui, 350.0, 100.0, 20);
    assert_eq!(seen(&mut ui), ("two".to_owned(), 1));
    assert!(ui.visible_texts().contains(&"open: 1".to_owned()));
    swipe(&mut ui, 100.0, 350.0, 20);
    assert_eq!(seen(&mut ui), ("one".to_owned(), 0));
}

#[test]
fn it_goes_back_from_a_short_pull_from_the_ends_and_where_its_refused() {
    let mut short = ui(false);
    swipe(&mut short, 350.0, 280.0, 60);
    assert_eq!(seen(&mut short), ("one".to_owned(), 0));
    swipe(&mut short, 50.0, 350.0, 20);
    assert_eq!(seen(&mut short), ("one".to_owned(), 0), "there's none before the first");
    let mut refused = ui(true);
    swipe(&mut refused, 350.0, 50.0, 20);
    assert_eq!(seen(&mut refused), ("one".to_owned(), 0));
}

#[test]
fn a_tab_far_away_is_gone_to_past_those_between_and_only_the_near_are_made() {
    let mut ui = ui(false);
    assert!(ui.find("three").is_none());
    ui.click_key("tab-four");
    ui.run(0.05);
    assert!(NAMES.iter().all(|name| ui.find(name).is_some()), "all are passed on the way");
    assert_eq!(seen(&mut ui), ("four".to_owned(), 3));
    assert!(ui.find("one").is_none() && ui.find("three").is_some());
}

#[test]
fn only_the_open_page_is_there_for_keys_and_screen_readers() {
    let mut ui = ui(false);
    let reached: Vec<String> = ui.focusables().into_iter().map(|(key, ..)| key).collect();
    assert!(reached.contains(&"in-one".to_owned()) && !reached.contains(&"in-two".to_owned()), "{reached:?}");
}
