use guipui::component::{Cx, Function, component};
use guipui::element::{Element, column, list, row, text};
use guipui::geometry::{Point, Size};
use guipui::paint::{Color, Transform};
use guipui::style::Align;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Hit,
    Shown,
}

fn toggle(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let open = cx.state("value", || false);
    column().key("toggle").size(100, 40).on_press(open.toggle()).child(text(format!("open={}", open.get())))
}

fn named(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let name = cx.state("value", || "nobody".to_owned());
    column().size(100, 40).child(text(format!("name={}", name.get())))
}

fn other_toggle(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let open = cx.state("value", || false);
    column().size(100, 40).child(text(format!("other={}", open.get())))
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

#[test]
fn a_different_component_in_the_same_place_starts_afresh() {
    let mut ui = ui(column().child(component(toggle, ())));
    ui.click_key("toggle");
    assert_eq!(ui.visible_texts(), ["open=true"]);
    ui.set_root(column().child(component(named, ())));
    assert_eq!(ui.visible_texts(), ["name=nobody"]);
    ui.set_root(column().child(component(toggle, ())));
    ui.click_key("toggle");
    ui.set_root(column().child(component(other_toggle, ())));
    assert_eq!(ui.visible_texts(), ["other=false"]);
}

#[test]
fn a_child_that_comes_and_goes_leaves_its_siblings_state_alone() {
    let root = |banner: bool| {
        column().child(banner.then(|| text("banner"))).child(component(toggle, ())).child(component(named, ()))
    };
    let mut ui = ui(root(false));
    ui.click_key("toggle");
    ui.set_root(root(true));
    assert_eq!(ui.visible_texts(), ["banner", "open=true", "name=nobody"]);
    ui.set_root(root(false));
    assert_eq!(ui.visible_texts(), ["open=true", "name=nobody"]);
}

#[test]
fn a_missing_child_takes_no_room() {
    let root = |banner: bool| {
        column()
            .gap(10)
            .child(column().key("first").size(50, 20))
            .child(banner.then(|| text("banner")))
            .child(column().key("last").size(50, 20))
    };
    let mut ui = ui(root(false));
    assert_eq!(ui.rect("last").y, 30.0);
}

fn counter(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let count = cx.state("value", || 0);
    column().size(100, 40).on_appear(0.5, count.set(count.get() + 1)).child(text(format!("count={}", count.get())))
}

#[test]
fn a_component_can_change_its_own_state_as_it_appears() {
    let mut ui = ui(column().child(component(counter, ())));
    assert_eq!(ui.run(1.0), []);
    assert_eq!(ui.visible_texts(), ["count=1"]);
}

#[test]
fn functions_are_equal_when_they_are_the_same_code_given_the_same() {
    let plain = || Function::new(|value: u32| value + 1);
    let above = |least: u32| Function::with(least, |least: &u32, value: u32| value.max(*least));
    assert!(plain() == plain());
    assert!(above(3) == above(3));
    assert!(above(3) != above(4));
    assert!(plain() != above(1));
    assert_eq!((plain().call(4), above(9).call(4)), (5, 9));
    let captured = 3;
    let capturing = || Function::new(move |value: u32| value + captured);
    assert!(capturing() != capturing(), "nothing says what it captured");
    let kept = capturing();
    assert!(kept.clone() == kept);
}

#[test]
fn elements_are_pressed_where_they_are_drawn() {
    let moved = Transform { translate: Point::new(200.0, 0.0), ..Transform::default() };
    let root = column().child(column().key("button").size(50, 50).transform(moved).on_press(Msg::Hit));
    let mut ui = ui(root);
    assert_eq!(ui.click(Point::new(225.0, 25.0)).messages, [Msg::Hit]);
    assert!(ui.click(Point::new(25.0, 25.0)).messages.is_empty());
}

#[test]
fn children_move_with_their_parents() {
    let grown = Transform { scale: Point::new(2.0, 2.0), origin: Point::ZERO, ..Transform::default() };
    let root = column()
        .child(column().size(100, 100).transform(grown).child(column().key("button").size(50, 50).on_press(Msg::Hit)));
    let mut ui = ui(root);
    assert_eq!(ui.click(Point::new(90.0, 90.0)).messages, [Msg::Hit]);
    assert!(ui.click(Point::new(110.0, 110.0)).messages.is_empty());
}

#[test]
fn a_ui_whose_motions_have_settled_is_at_rest() {
    let slide_in = |input: &guipui::element::MotionInput| {
        let left = (1.0 - input.age).max(0.0) * 100.0;
        let transform = Transform { translate: Point::new(left, 0.0), ..Transform::default() };
        if input.age >= 1.0 { transform.settled() } else { transform.into() }
    };
    let mut ui = ui(column().child(column().size(50, 50).motion(slide_in)));
    assert!(ui.animating());
    ui.run(1.1);
    assert!(!ui.animating());
}

#[test]
fn a_ui_waiting_to_send_a_timed_message_says_when_instead_of_drawing() {
    let mut ui = ui(column().child(column().size(50, 50).on_appear(0.5, Msg::Shown)));
    ui.display_list();
    assert!(!ui.needs_frame());
    assert_eq!(ui.next_timer(), Some(0.5));
    ui.idle(0.45);
    assert_eq!(ui.run(0.1), [Msg::Shown]);
    assert_eq!(ui.next_timer(), None);
}

#[test]
fn time_spent_idle_does_not_count_for_what_began_after_it() {
    let shown = |wait: f32| column().child(column().size(50, 50).key("late").on_appear(wait, Msg::Shown));
    let mut ui = ui(column());
    ui.display_list();
    ui.set_root(shown(1.0));
    ui.layout();
    ui.idle(30.0);
    assert_eq!(ui.run(0.1), []);
    assert!(ui.next_timer().is_some_and(|due| due > 0.8));
}

macro_rules! tally {
    ($name:ident) => {
        fn $name(cx: &mut Cx, _props: &()) -> Element<Msg> {
            let count = cx.state("count", || 0);
            text(format!("{}", count.get())).key("tally").on_press(count.set(count.get() + 1))
        }
    };
}

tally!(apples);
tally!(pears);

#[test]
fn two_components_that_read_the_same_are_still_two() {
    let mut ui = ui(column().child(component(apples, ())));
    ui.click_key("tally");
    assert_eq!(ui.visible_texts(), ["1"]);
    ui.set_root(column().child(component(pears, ())));
    assert_eq!(ui.visible_texts(), ["0"]);
}

fn plate(cx: &mut Cx, _: &()) -> Element<&'static str> {
    let shown = cx.state("shown", || 0);
    let more = shown.update(|shown| *shown += 1);
    let wide = cx.context::<Wide>().map_or(20.0, |wide| wide.0);
    row()
        .key("plate")
        .width(wide)
        .height(20)
        .background(Color::BLACK)
        .radius(3)
        .child(row().key("inner").size(5, 5).label(shown.get().to_string()).on_press(more))
}

#[derive(Clone, PartialEq)]
struct Wide(f32);

#[test]
fn what_is_asked_of_a_component_is_asked_of_what_it_renders_to() {
    let mut ui = Ui::new(Size::new(200.0, 100.0), row());
    let twice = |_: &mut Cx, _: &()| component(plate, ()).key("within").min_height(30);
    ui.set_root(row().align(Align::Start).child(component(twice, ()).key("mine").width(90).pad(4).on_press("pressed")));
    let (mine, plate) = (ui.rect("mine"), ui.rect("plate"));
    assert_eq!((mine, plate.size()), (plate, Size::new(90.0, 30.0)));
    assert_eq!(ui.rect("within"), plate);
    assert_eq!(ui.find("plate").unwrap().paint.radius, 3.0, "what it wasn't asked for stays");
    assert_eq!(ui.click(Point::new(80.0, 15.0)).messages, ["pressed"]);
    let _ = ui.click_key("inner");
    let inner = ui.find("inner").unwrap().semantics.as_ref().and_then(|said| said.label.clone());
    assert_eq!(inner.as_deref(), Some("1"));
    assert_eq!(ui.rect("plate").size(), Size::new(90.0, 30.0), "it stays so when only its own state changes");
    ui.set_root(row().align(Align::Start).child(component(twice, ()).key("mine")));
    assert_eq!(ui.rect("plate").size(), Size::new(20.0, 30.0), "and goes with what asked for it");
    assert!(ui.click(Point::new(15.0, 15.0)).messages.is_empty());
}

#[test]
fn a_component_has_what_is_provided_to_it() {
    let around = |wide: f32| row::<&'static str>().align(Align::Start).child(component(plate, ()).provide(Wide(wide)));
    let mut ui = Ui::new(Size::new(200.0, 100.0), around(50.0));
    assert_eq!(ui.rect("plate").width, 50.0);
    ui.set_root(around(70.0));
    assert_eq!(ui.rect("plate").width, 70.0);
}

struct Frame(&'static str, Vec<Element<Msg>>);

impl PartialEq for Frame {
    fn eq(&self, _other: &Frame) -> bool {
        false
    }
}

fn frame(cx: &mut Cx, props: &Frame) -> Element<Msg> {
    let taps = cx.state("taps", || 0);
    column().child(column().key(props.0).size(100, 20).on_press(taps.update(|taps| *taps += 1))).child(props.1.clone())
}

fn framed(name: &'static str, shown: Vec<Element<Msg>>) -> Element<Msg> {
    component(frame, Frame(name, shown))
}

fn page() -> Element<Msg> {
    column().key("page").child(component(toggle, ()))
}

fn either(cx: &mut Cx, _props: &()) -> Element<Msg> {
    if cx.screen().width < 300.0 {
        framed("drawer", vec![framed("bars", vec![page()])])
    } else {
        row().child(column().child(page()))
    }
}

#[test]
fn a_page_laid_out_in_another_way_keeps_its_state() {
    let mut ui = ui(component(either, ()));
    ui.click_key("toggle");
    for width in [200.0, 400.0, 200.0] {
        ui.resize(Size::new(width, 300.0));
        assert_eq!(ui.visible_texts(), ["open=true"], "at {width}");
    }
}

#[test]
fn what_no_component_made_keeps_its_state_too() {
    let mut ui = ui(framed("bars", vec![page()]));
    ui.click_key("toggle");
    ui.set_root(row().child(column().child(page())));
    assert_eq!(ui.visible_texts(), ["open=true"]);
}

fn twice(_cx: &mut Cx, _props: &()) -> Element<Msg> {
    column().child(framed("first", vec![page()])).child(framed("second", vec![page()]))
}

#[test]
fn one_key_shown_by_two_components_stays_with_each_as_they_render_again() {
    let mut ui = ui(component(twice, ()));
    ui.click_key("toggle");
    assert_eq!(ui.visible_texts(), ["open=true", "open=false"]);
    for name in ["second", "first", "second"] {
        ui.click_key(name);
        assert_eq!(ui.visible_texts(), ["open=true", "open=false"], "after {name}");
    }
}

#[test]
fn rows_may_hand_the_same_key_to_what_each_of_them_shows() {
    let mut ui = ui(list(4, 60, |_| framed("bars", vec![page()])).size(200, 240));
    ui.click_key("toggle");
    assert_eq!(ui.visible_texts(), ["open=true", "open=false", "open=false", "open=false"]);
    ui.click_key("bars");
    assert_eq!(ui.visible_texts(), ["open=true", "open=false", "open=false", "open=false"]);
}
