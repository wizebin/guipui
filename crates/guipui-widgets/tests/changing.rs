use guipui::animation::Feel;
use guipui::component::{Cx, component};
use guipui::element::{Element, column, row, stack, text};
use guipui::geometry::Size;
use guipui::paint::Transform;
use guipui::platform::Preferences;
use guipui::ui::Ui;
use guipui_widgets::changing::changing;

const WIDTH: f32 = 400.0;
const EDGE: f32 = 10.0;

/// Which page, and what's new on it.
type At = (usize, usize);

fn counter(cx: &mut Cx, (page, build): &At) -> Element<()> {
    let count = cx.state("count", || 0);
    column()
        .child(row().key(format!("add-{page}")).size(50, 50).on_press(count.update(|count| *count += 1)))
        .child(text(format!("page {page} build {build} count {}", count.get())))
}

fn deck(cx: &mut Cx, now: &At) -> Element<()> {
    let change = changing(cx, "page", *now, |(page, _)| *page, Feel::SMOOTH);
    let page = |at: &At| stack().key(format!("at-{}", at.0)).fill().child(component(counter, *at));
    let way = change.both().map_or(1.0, |(before, after)| if after.0 > before.0 { 1.0 } else { -1.0 });
    let push =
        change.along().motion_sized(move |along, size| Transform::NONE.moved((way * (1.0 - along) * size.width, 0.0)));
    stack().size(WIDTH, 300).padding(EDGE).clip().children(change.before(page)).child(change.after(page).motion(push))
}

fn ui() -> Ui<()> {
    let mut ui = Ui::new(Size::new(WIDTH, 300.0), component(deck, (0, 0)));
    ui.run(0.1);
    ui
}

fn go(ui: &mut Ui<()>, at: At, seconds: f32) {
    ui.set_root(component(deck, at));
    ui.run(seconds);
}

fn there(ui: &mut Ui<()>) -> Vec<usize> {
    (0..4).filter(|page| ui.find(&format!("at-{page}")).is_some()).collect()
}

fn reached(ui: &mut Ui<()>) -> Vec<String> {
    ui.focusables().into_iter().map(|(key, ..)| key).collect()
}

/// How far a page is from filling the panel, which is where it's drawn and not where it's laid out.
fn away(ui: &mut Ui<()>, page: &str) -> f32 {
    ui.point_on(page).x - WIDTH / 2.0
}

#[test]
fn whats_leaving_stays_until_the_new_one_has_settled_and_then_it_rests() {
    let mut ui = ui();
    assert_eq!((there(&mut ui), ui.rect("at-0").size()), (vec![0], Size::new(WIDTH - 2.0 * EDGE, 280.0)));
    go(&mut ui, (1, 0), 0.05);
    assert_eq!(there(&mut ui), [0, 1]);
    assert!(away(&mut ui, "at-0") == 0.0 && (10.0..390.0).contains(&away(&mut ui, "at-1")));
    assert_eq!(reached(&mut ui), ["add-1"]);
    ui.run(2.0);
    assert_eq!((there(&mut ui), away(&mut ui, "at-1")), (vec![1], 0.0));
    ui.display_list();
    assert!(!ui.animating() && !ui.needs_frame());
}

#[test]
fn something_new_on_the_same_page_is_no_change_and_each_keeps_its_own_state() {
    let mut ui = ui();
    ui.click_key("add-0");
    go(&mut ui, (0, 1), 0.02);
    assert_eq!(ui.visible_texts(), ["page 0 build 1 count 1"]);
    go(&mut ui, (1, 0), 0.05);
    ui.activate_key("add-1");
    assert_eq!(ui.visible_texts(), ["page 0 build 1 count 1", "page 1 build 0 count 1"]);
    ui.run(2.0);
    assert_eq!(ui.visible_texts(), ["page 1 build 0 count 1"]);
    go(&mut ui, (0, 0), 2.0);
    assert_eq!(ui.visible_texts(), ["page 0 build 0 count 0"], "what has left starts again");
}

#[test]
fn going_back_to_whats_leaving_turns_round_from_where_it_is() {
    let mut ui = ui();
    ui.click_key("add-0");
    go(&mut ui, (1, 0), 0.1);
    let before = away(&mut ui, "at-1");
    go(&mut ui, (0, 2), 0.004);
    let after = away(&mut ui, "at-1");
    assert!((10.0..390.0).contains(&before) && (after - before).abs() < 20.0, "{before} then {after}");
    assert_eq!(reached(&mut ui), ["add-0"]);
    go(&mut ui, (1, 1), 0.05);
    assert_eq!(reached(&mut ui), ["add-1"], "and round again");
    go(&mut ui, (0, 2), 2.0);
    assert_eq!((there(&mut ui), ui.visible_texts()), (vec![0], vec!["page 0 build 2 count 1".to_owned()]));
    assert!(!ui.animating());
    go(&mut ui, (3, 0), 2.0);
    assert_eq!(there(&mut ui), [3]);
}

#[test]
fn going_anywhere_else_ends_the_first_change_at_once() {
    let mut ui = ui();
    go(&mut ui, (1, 0), 0.05);
    go(&mut ui, (3, 0), 0.05);
    assert_eq!(there(&mut ui), [1, 3]);
    assert!(away(&mut ui, "at-1") == 0.0 && away(&mut ui, "at-3") > 10.0);
    ui.run(2.0);
    assert_eq!(there(&mut ui), [3]);
}

#[test]
fn with_less_motion_its_there_at_once() {
    let mut ui = ui();
    ui.set_preferences(Preferences { less_motion: true, ..Preferences::default() });
    go(&mut ui, (1, 0), 0.034);
    assert_eq!((there(&mut ui), away(&mut ui, "at-1")), (vec![1], 0.0));
}

fn beside(cx: &mut Cx, now: &usize) -> Element<()> {
    let own = cx.state("left", || 7_u64);
    let halves = ["left", "right"].map(|name| {
        let change = changing(cx, name, *now, |now| *now, Feel::SMOOTH);
        let page = |at: &usize| text(format!("{name} {at}"));
        stack().children(change.before(page)).child(change.after(page))
    });
    column().child(text(own.get().to_string())).children(halves)
}

#[test]
fn two_in_one_component_are_apart() {
    let mut ui = Ui::new(Size::new(WIDTH, 300.0), component(beside, 0));
    ui.run(0.1);
    ui.set_root(component(beside, 1));
    ui.run(0.05);
    assert_eq!(ui.visible_texts(), ["7", "left 0", "left 1", "right 0", "right 1"]);
    ui.run(2.0);
    assert_eq!(ui.visible_texts(), ["7", "left 1", "right 1"]);
    ui.display_list();
    assert!(!ui.needs_frame());
}
