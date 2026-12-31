use guipui::component::{Cx, component};
use guipui::element::{Element, column, native, row, scroll, stack, text};
use guipui::event::{Direction, Event, Key, PointerId, PointerKind};
use guipui::geometry::{Point, Rect, Size};
use guipui::native::{Data, Natives};
use guipui::paint::Color;
use guipui::paint::image::{Pixmap, Textures};
use guipui::style::Float;
use guipui::text::fonts::Fonts;
use guipui::ui::{Options, Ui};

type View = Element<String>;

fn on_a_phone(root: View) -> Ui<String> {
    let mut ui = Ui::new(Size::new(100.0, 100.0), root);
    ui.set_natives(true);
    ui
}

fn web() -> View {
    native("web", "https://example.com").key("web")
}

fn drawn(ui: &mut Ui<String>) -> Pixmap {
    ui.render(1.0, &Fonts::new(), &Textures::new())
}

fn alpha(picture: &Pixmap, x: u32, y: u32) -> f32 {
    f32::from(picture.pixel(x, y)[3]) / 255.0
}

#[test]
fn what_stands_in_for_it_is_shown_only_where_there_are_none() {
    let page = || web().child(text("Only on a phone").key("instead"));
    let mut ui = Ui::new(Size::new(100.0, 100.0), page());
    assert!(ui.rect_of("instead").is_some());
    let mut ui = on_a_phone(page());
    assert!(ui.rect_of("instead").is_none());
    let views = ui.native_views();
    assert_eq!(
        (views.len(), &*views[0].native.name, &*views[0].native.given.text()),
        (1, "web", "https://example.com")
    );
}

#[test]
fn whats_behind_it_is_cut_away_and_whats_over_it_isnt() {
    let card = row().size(20, 20).background(Color::srgb(1.0, 0.0, 0.0));
    let mut ui = on_a_phone(stack().fill().background(Color::WHITE).child(web().size(50, 50)).child(card));
    let picture = drawn(&mut ui);
    let seen = [(10, 10), (40, 40), (70, 70)].map(|(x, y)| alpha(&picture, x, y));
    assert_eq!(seen, [1.0, 0.0, 1.0]);
    let mut ui = Ui::new(Size::new(100.0, 100.0), stack().fill().background(Color::WHITE).child(web().size(50, 50)));
    assert_eq!(alpha(&drawn(&mut ui), 40, 40), 1.0, "nothing is behind it on a desk");
}

#[test]
fn its_cut_through_all_that_its_in_as_much_as_that_shows() {
    let group =
        column().size(60, 60).radius(20).clip().opacity(0.5).background(Color::srgb(0.0, 0.0, 1.0)).child(web());
    let mut ui = on_a_phone(column().fill().background(Color::WHITE).child(group));
    let picture = drawn(&mut ui);
    assert!((alpha(&picture, 30, 30) - 0.5).abs() < 0.02, "{}", alpha(&picture, 30, 30));
    assert_eq!(alpha(&picture, 0, 0), 1.0, "the rounded corner shows the page");
    assert_eq!(alpha(&picture, 80, 80), 1.0);
}

#[test]
fn its_followed_as_its_scrolled_and_known_when_its_out_of_sight() {
    let page = scroll().key("page").fill().child(column().child(web().height(60)).child(row().height(400)));
    let mut ui = on_a_phone(page);
    let view = |ui: &mut Ui<String>| ui.native_views().remove(0);
    let first = view(&mut ui);
    assert_eq!((first.rect, first.seen), (Rect::new(0.0, 0.0, 100.0, 60.0), first.rect));
    assert!(first.ways.up && !first.ways.down && !first.ways.left);
    ui.scroll_to("page", 30.0);
    let next = view(&mut ui);
    assert_eq!((next.rect.y, next.seen), (-30.0, Rect::new(0.0, 0.0, 100.0, 30.0)));
    assert!(next.ways.up && next.ways.down);
    ui.scroll_to("page", 200.0);
    let gone = view(&mut ui);
    assert!(gone.seen.is_empty() && gone.id == first.id);
}

#[test]
fn whats_open_over_it_has_the_pointer_there() {
    let menu = row().size(30, 30).background(Color::WHITE).on_press("menu".to_owned());
    let mut ui = on_a_phone(stack().fill().child(web()).child(menu));
    assert!(ui.native_at(Point::new(10.0, 10.0)).is_none());
    assert!(ui.native_at(Point::new(60.0, 60.0)).is_some());
    let asks = column().float(Float::screen()).background(Color::BLACK.with_alpha(0.5)).blocks_pointer(true);
    let asks = asks.child(column().size(20, 20).focus_scope());
    let mut ui = on_a_phone(column().fill().child(web()).child(asks));
    assert!(ui.native_at(Point::new(90.0, 90.0)).is_none());
    assert!(!ui.native_views()[0].reachable);
}

#[test]
fn what_it_says_comes_as_a_message() {
    let heard = web().on_told("title", |title: &Data| title.text().into_owned());
    let mut ui = on_a_phone(heard.map(|title| format!("Page: {title}")));
    let id = ui.native_views()[0].id;
    assert_eq!(ui.native_told(id, "title", &"Example".into()).messages, ["Page: Example"]);
    assert!(!ui.native_told(id, "other", &Data::default()).consumed);
}

#[test]
fn a_drag_from_it_scrolls_what_its_in() {
    let page = scroll().key("page").fill().child(column().child(web().height(60)).child(row().height(400)));
    let mut ui = on_a_phone(page);
    let kind = PointerKind::Touch;
    ui.handle(Event::PointerDown { pointer: PointerId(1), position: Point::new(50.0, 50.0), kind });
    ui.handle(Event::PointerMove { pointer: PointerId(1), position: Point::new(50.0, 30.0), kind });
    ui.handle(Event::PointerMove { pointer: PointerId(1), position: Point::new(50.0, 10.0), kind });
    assert!(ui.native_views()[0].rect.y < 0.0);
}

#[test]
fn going_back_is_first_for_whats_open_and_then_for_the_view() {
    let page = |open: bool| {
        let menu = column().size(20, 20).focus_scope().on_back("closed".to_owned());
        column().fill().on_back("left".to_owned()).child(web()).child(open.then_some(menu))
    };
    let mut ui = on_a_phone(page(true));
    assert_eq!(ui.native_back(&[]), None);
    assert_eq!(ui.handle(Event::Back).messages, ["closed"]);
    ui.set_root(page(false));
    let id = ui.native_views()[0].id;
    assert_eq!(ui.native_back(&[]), Some(id));
    assert_eq!(ui.native_back(&[id]), None);
    assert_eq!(ui.handle(Event::Back).messages, ["left"]);
}

#[test]
fn whats_cut_off_by_a_scroll_isnt_cut_away_beyond_it() {
    let card = column().height(60).radius(8).clip().background(Color::BLACK).child(web());
    let page = scroll().height(60).child(column().child(row().height(30)).child(card).child(row().height(90)));
    let mut ui = on_a_phone(column().fill().background(Color::WHITE).child(page));
    let picture = drawn(&mut ui);
    assert_eq!([50, 70, 85].map(|y| alpha(&picture, 50, y)), [0.0, 1.0, 1.0], "{:#?}", ui.display_list());
}

#[test]
fn touching_a_view_scrolls_nothing() {
    let page = scroll().height(60).child(row().height(40)).child(column().height(50).child(web()));
    let mut ui = on_a_phone(page);
    let before = ui.native_views()[0].clone();
    ui.native_focused(before.id);
    assert_eq!(ui.focused(), Some(before.id));
    assert_eq!(ui.native_views()[0].rect, before.rect);
}

#[test]
fn only_the_named_have_views_and_tab_goes_into_them() {
    let field = |key: &str| column().size(20, 20).key(key).focusable(true);
    let map = native("map", "").key("map").child(field("instead"));
    let page = row().child(field("before")).child(web()).child(map).child(field("after"));
    let options = Options { tab_moves_focus: true, ..Options::default() };
    let mut ui = Ui::new(Size::new(100.0, 100.0), page).with_options(options);
    ui.set_natives(Natives::Named(["web".into()].into()));
    assert_eq!(ui.native_views().len(), 1);
    let mut stops = || {
        ui.handle(Event::Key(Key::Tab));
        ui.focused_key().unwrap()
    };
    assert_eq!([(); 5].map(|()| stops()), ["before", "web", "instead", "after", "before"]);
}

#[test]
fn a_view_stays_one_size_as_its_scrolled() {
    let card = column().pad(17).child(column().height(40).radius(6).clip().child(web()));
    let page = scroll().key("feed").fill().child(row().height(44)).child(card).child(row().height(3000));
    for pixels in [1.0, 2.111, 3.0] {
        let mut ui = on_a_phone(page.clone());
        ui.set_pixel_snap(Some(pixels));
        let first = ui.native_views()[0].clone();
        for step in 1..100 {
            ui.scroll_to("feed", f64::from(step) * 0.37);
            let view = ui.native_views()[0].clone();
            assert_eq!((view.size, view.scale), (first.size, 1.0), "at {pixels}, step {step}");
            assert!(view.size.width >= view.rect.width - 0.001 && view.size.height >= view.rect.height - 0.001);
        }
    }
}

#[test]
fn a_finger_on_it_while_what_its_in_glides_is_for_that() {
    let page = scroll().key("page").fill().child(column().child(web().height(60)).child(row().height(4000)));
    let mut ui = on_a_phone(page);
    let (pointer, kind, touched) = (PointerId(1), PointerKind::Touch, Point::new(50.0, 10.0));
    let at = |y: f32| Point::new(50.0, y);
    ui.handle(Event::PointerDown { pointer, position: at(90.0), kind });
    for y in [85.0, 80.0, 75.0, 70.0] {
        ui.handle(Event::PointerMove { pointer, position: at(y), kind });
        ui.tick(1.0 / 60.0);
    }
    assert!(ui.native_at(touched).is_some());
    ui.handle(Event::PointerUp { pointer, position: at(70.0) });
    assert!(ui.coasting() && ui.native_at(touched).is_none());
    ui.handle(Event::PointerDown { pointer, position: touched, kind });
    ui.handle(Event::PointerUp { pointer, position: touched });
    assert!(!ui.coasting() && ui.native_at(touched).is_some());
}

#[test]
fn arrows_go_past_one_that_tab_goes_into() {
    let field = |key: &str| row().key(key).size(20, 20).on_press(key.to_owned());
    let page = row().child(field("before")).child(web().size(20, 20)).child(field("after"));
    let mut ui = Ui::new(Size::new(100.0, 100.0), page);
    ui.set_natives(Natives::Named(["web".into()].into()));
    ui.focus_key("before");
    ui.handle(Event::Nav(Direction::Right));
    assert_eq!(ui.focused_key().as_deref(), Some("after"));
}

fn holder(_: &mut Cx, _: &()) -> View {
    web().child(text("Instead").key("instead"))
}

#[test]
fn which_there_are_can_change_later_for_those_in_components() {
    let mut ui = Ui::new(Size::new(100.0, 100.0), column().child(component(holder, ())));
    for there in [false, true, false] {
        ui.set_natives(there);
        assert_eq!(ui.rect_of("instead").is_none(), there);
        assert_eq!(ui.check(), Ok(()));
    }
}

#[test]
fn only_one_that_the_host_has_is_asked_to_go_back() {
    let mut ui = Ui::new(Size::new(100.0, 100.0), web());
    ui.set_natives(Natives::Named(["map".into()].into()));
    assert_eq!(ui.native_back(&[]), None);
    ui.set_natives(true);
    assert!(ui.native_back(&[]).is_some());
}
