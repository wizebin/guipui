use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use guipui::animation::{Curve, Feel, Steps, between};
use guipui::component::{Cx, Emitter, SideEffect, component};
use guipui::element::{Element, column, row, text};
use guipui::geometry::{Point, Size};
use guipui::paint::Transform;
use guipui::platform::Preferences;
use guipui::style::Align;
use guipui::ui::Ui;
use guipui::ui::layout::Place;

const FRAME: f32 = 1.0 / 60.0;

fn along(value: f32) -> Transform {
    Transform { translate: Point::new(value, 0.0), ..Transform::default() }
}

fn ui<M: Clone + Send + Sync + 'static>(root: Element<M>) -> Ui<M> {
    let mut ui = Ui::new(Size::new(400.0, 300.0), root);
    ui.tick(FRAME);
    ui
}

/// Where the box is drawn, and what the words say.
fn seen<M: Clone + Send + Sync + 'static>(ui: &mut Ui<M>) -> (f32, String) {
    ui.display_list();
    let left = (0..400).find(|x| ui.key_at(Point::new(*x as f32 + 0.5, 5.0)).as_deref() == Some("box"));
    (left.unwrap_or(400) as f32, ui.visible_texts().join(" "))
}

fn page(moving: Element<()>, press: Element<()>, words: String) -> Element<()> {
    column().child(row().child(moving.key("box").size(10, 10).on_press(()))).child(press.key("go")).child(text(words))
}

fn sequence(cx: &mut Cx, _: &()) -> Element<()> {
    let slide = cx.animated("slide", 0.0);
    let state = cx.state("state", || "idle");
    let steps = Steps::new()
        .ease_to(100.0, 0.5, Curve::Linear)
        .then(state.set("there"))
        .wait(0.5)
        .ease_to(40.0, 0.2, Curve::Out)
        .then(state.set("back"));
    let go = text("go").on_press((state.set("going"), slide.play(steps)));
    page(column().motion(slide.motion(along)), go, state.get().to_string())
}

#[test]
fn steps_follow_one_another() {
    let mut ui = ui(component(sequence, ()));
    assert!(!ui.animating());
    ui.click_key("go");
    assert!(ui.needs_frame());
    ui.run(0.25);
    let (left, words) = seen(&mut ui);
    assert!((45.0..=55.0).contains(&left) && words.ends_with("going"), "{left} {words}");
    ui.run(0.5);
    let (left, words) = seen(&mut ui);
    assert!(left == 100.0 && words.ends_with("there"), "{left} {words}");
    ui.run(0.6);
    let (left, words) = seen(&mut ui);
    assert!(left == 40.0 && words.ends_with("back"), "{left} {words}");
    assert!(!ui.needs_frame(), "it rests once there's nothing more to do");
}

#[test]
fn a_long_frame_does_all_that_was_due() {
    let mut ui = ui(component(sequence, ()));
    ui.click_key("go");
    ui.tick(5.0);
    let (left, words) = seen(&mut ui);
    assert!(left == 40.0 && words.ends_with("back"), "{left} {words}");
}

#[test]
fn less_motion_goes_straight_to_the_end_of_each() {
    let mut ui = ui(component(sequence, ()));
    ui.set_preferences(Preferences { less_motion: true, ..Preferences::default() });
    ui.click_key("go");
    ui.tick(FRAME);
    let (left, words) = seen(&mut ui);
    assert!(left == 100.0 && words.ends_with("there"), "{left} {words}");
    ui.run(0.6);
    assert!(seen(&mut ui).1.ends_with("back"));
}

fn aimed(cx: &mut Cx, _: &()) -> Element<()> {
    let away = cx.state("away", || false);
    let slide = cx.animated("slide", 0.0);
    slide.aim(if *away.get() { 100.0 } else { 0.0 }, Feel::BOUNCY);
    page(column().motion(slide.motion(along)), text("go").on_press(away.toggle()), String::new())
}

#[test]
fn a_spring_passes_its_target_and_comes_to_rest_there() {
    let mut ui = ui(component(aimed, ()));
    ui.click_key("go");
    let mut furthest = 0.0_f32;
    let mut frames = 0;
    while ui.animating() {
        ui.tick(FRAME);
        furthest = furthest.max(seen(&mut ui).0);
        frames += 1;
        assert!(frames < 240, "it never came to rest");
    }
    assert!((102.0..130.0).contains(&furthest), "{furthest}");
    assert_eq!(seen(&mut ui).0, 100.0);
}

fn looping(cx: &mut Cx, busy: &bool) -> Element<()> {
    let beat = cx.animated("beat", 0.0);
    let busy = *busy;
    let steps = if busy {
        Steps::new().ease_to(50.0, 0.1, Curve::InOut).ease_to(0.0, 0.1, Curve::InOut)
    } else {
        Steps::new().ease_to(50.0, 0.0, Curve::InOut).then(SideEffect(Arc::new(|| {})))
    };
    page(column().motion(beat.motion(along)), text("go").on_press(beat.play(steps.forever())), String::new())
}

#[test]
fn some_go_on_forever_unless_they_take_no_time() {
    let mut busy = ui(component(looping, true));
    busy.click_key("go");
    busy.run(20.0);
    assert!(busy.animating());
    let mut instant = ui(component(looping, false));
    instant.click_key("go");
    instant.run(1.0);
    assert!(!instant.animating());
}

fn counted(cx: &mut Cx, finished: &Emitter<u32>) -> Element<()> {
    let slide = cx.animated("slide", 0.0);
    let steps = Steps::new().ease_to(100.0, 0.5, Curve::Linear).then(finished.emit(1));
    page(column().motion(slide.motion(along)), text("go").on_press(slide.play(steps)), String::new())
}

#[test]
fn what_was_to_follow_is_forgotten_if_something_else_is_played_or_it_goes() {
    let count = Arc::new(AtomicU32::new(0));
    let counting = count.clone();
    let finished = Emitter::new(move |more| {
        counting.fetch_add(more, Ordering::Relaxed);
    });
    let mut ui = ui(component(counted, finished));
    ui.click_key("go");
    ui.run(0.3);
    ui.click_key("go");
    ui.run(0.3);
    assert_eq!(count.load(Ordering::Relaxed), 0);
    ui.run(0.3);
    assert_eq!(count.load(Ordering::Relaxed), 1);
    ui.click_key("go");
    ui.set_root(column());
    ui.run(1.0);
    assert_eq!(count.load(Ordering::Relaxed), 1);
}

fn leaving(cx: &mut Cx, _: &()) -> Element<&'static str> {
    let fade = cx.animated("fade", 1.0);
    let leave = Steps::new().ease_to(0.0, 0.2, Curve::Out);
    column()
        .child(column().size(10, 10).motion(fade.motion(|opacity| Transform { opacity, ..along(0.0) })).on_rest("gone"))
        .child(text("go").key("go").on_press(fade.play(leave)))
}

#[test]
fn an_app_hears_when_a_motion_rests() {
    for less_motion in [false, true] {
        let mut ui = ui(component(leaving, ()));
        ui.set_preferences(Preferences { less_motion, ..Preferences::default() });
        assert!(ui.run(1.0).is_empty(), "it hasn't moved yet");
        ui.click_key("go");
        assert_eq!(ui.run(1.0), ["gone"]);
    }
}

#[test]
fn curves_go_from_one_end_to_the_other() {
    for curve in [Curve::Linear, Curve::In, Curve::Out, Curve::InOut] {
        assert_eq!((curve.at(0.0), curve.at(1.0)), (0.0, 1.0));
        assert!((1..=100).all(|step| curve.at(step as f32 / 100.0) > curve.at((step - 1) as f32 / 100.0)));
    }
}

#[test]
fn one_goes_from_where_another_is_to_its_own_place() {
    let (small, large) = (Place::default(), Place::default());
    let grows = between(&small, &large);
    assert_eq!(grows(0.0), Transform::NONE, "nothing has been laid out");
    let page = row()
        .align(Align::Start)
        .child(row().size(40, 20).place_in(&small))
        .child(row().size(200, 50).place_in(&large));
    ui::<()>(page);
    let middle = |along: f32| grows(along).projection(&large.get()).apply(large.get().center()).expect("it faces here");
    assert_eq!([middle(0.0), middle(1.0)], [small.get().center(), large.get().center()]);
}
