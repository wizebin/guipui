use guipui::access::Role;
use guipui::component::{Cx, component};
use guipui::element::{Element, column, row, scroll, stack, text};
use guipui::geometry::{Insets, Size};
use guipui::paint::Color;
use guipui::style::Float;
use guipui::ui::Ui;
use guipui::ui::review::{Flaw, Problem};

type Made = Element<&'static str>;

const SMALL: Size = Size::new(200.0, 100.0);
const LARGE: Size = Size::new(400.0, 400.0);

fn button(name: &str) -> Made {
    row().size(80, 30).shrink(0).role(Role::Button).label(name).key(name).on_press("pressed")
}

fn shared_if_wide(cx: &mut Cx, _: &()) -> Made {
    let wide = cx.screen().width > 300.0;
    column().child(button("save")).child(wide.then(|| button("share")))
}

fn counting(cx: &mut Cx, _: &()) -> Made {
    let count = cx.state("count", || 0);
    let (so_far, next) = (*count.get(), count.setter());
    cx.effect("count", so_far, move |effects| effects.apply(next.set(so_far + 1)));
    column().child(text("counting"))
}

fn found(size: Size, page: Made) -> Vec<Problem> {
    Ui::new(size, page).review()
}

fn flaws(size: Size, page: Made) -> Vec<(String, Flaw)> {
    found(size, page).into_iter().map(|problem| (problem.what, problem.flaw)).collect()
}

fn of(name: &str, flaw: Flaw) -> Vec<(String, Flaw)> {
    vec![(format!("button {name:?}"), flaw)]
}

#[test]
fn what_is_below_the_window_is_cut_off_or_unseen_unless_it_can_be_scrolled_to() {
    let buttons = || [button("one"), button("two"), button("three"), button("four"), button("five")];
    let wrong =
        [("button \"four\"".to_owned(), Flaw::Cut(Size::new(0.0, 20.0))), ("button \"five\"".to_owned(), Flaw::Unseen)];
    assert_eq!(flaws(SMALL, column().children(buttons())), wrong);
    assert_eq!(found(SMALL, scroll().fill().children(buttons())), []);
}

#[test]
fn scrolling_one_way_does_not_bring_back_what_is_cut_off_the_other() {
    let page = scroll().fill().child(row().child(column().width(150).shrink(0)).child(button("far")));
    assert_eq!(flaws(SMALL, page), of("far", Flaw::Cut(Size::new(30.0, 0.0))));
}

#[test]
fn a_box_that_clips_hides_what_is_past_it() {
    let page = column().child(column().size(60, 60).clip().child(button("wide")));
    assert_eq!(flaws(SMALL, page), of("wide", Flaw::Cut(Size::new(20.0, 0.0))));
}

#[test]
fn what_sticks_out_of_a_painted_box_is_told_of_and_out_of_a_bare_one_is_not() {
    let card = |color: Option<Color>| {
        let card = column().size(60, 60).child(button("wide"));
        column().child(color.map_or_else(|| card.clone(), |color| card.clone().background(color)))
    };
    assert_eq!(flaws(LARGE, card(Some(Color::BLACK))), of("wide", Flaw::SticksOut(Size::new(20.0, 0.0))));
    assert_eq!(found(LARGE, card(None)), []);
}

#[test]
fn neighbours_that_run_into_each_other_overlap_and_a_button_on_a_card_does_not() {
    let pulled = button("two").margin(Insets { left: -20.0, ..Insets::ZERO });
    let over = flaws(LARGE, row().child(button("one")).child(pulled));
    assert_eq!(over, of("one", Flaw::Overlaps("button \"two\"".to_owned())));
    let card = stack().size(200, 100).child(button("card").size(200, 100)).child(button("close"));
    assert_eq!(found(LARGE, column().child(card)), []);
}

#[test]
fn words_over_words_overlap_and_words_without_room_are_squeezed() {
    let both = stack().size(200, 40).child(text("under")).child(text("over"));
    assert_eq!(flaws(LARGE, both), [("label \"under\"".to_owned(), Flaw::Overlaps("label \"over\"".to_owned()))]);
    let short = column().child(text("one two three four").width(60).height(20));
    let squeezed = flaws(LARGE, short);
    assert!(matches!(squeezed[..], [(_, Flaw::Squeezed(by))] if by.height > 10.0), "{squeezed:?}");
    assert_eq!(found(LARGE, column().width(60).child(text("one two three four").truncate())), []);
}

#[test]
fn a_press_that_something_else_would_take_is_told_of_but_not_under_a_menu() {
    let sheet = || column().size(200, 100).key("sheet").blocks_pointer(true);
    let covered = flaws(LARGE, stack().size(200, 100).child(button("under")).child(sheet()));
    assert_eq!(covered, of("under", Flaw::Covered("\"sheet\"".to_owned())));
    let menu = column().size(200, 100).child(button("under").child(sheet().float(Float::over())));
    assert_eq!(found(LARGE, menu), []);
}

#[test]
fn what_can_be_scrolled_from_under_a_bar_is_not_covered_by_it() {
    let bar = || row().absolute().size(200, 40).background(Color::BLACK).blocks_pointer(true);
    let page = |rows: usize| stack().size(200, 100).child(scroll().fill().children((0..rows).map(|_| button("row"))));
    assert_eq!(found(SMALL, page(9).child(bar())), []);
    assert_eq!(found(SMALL, page(1).child(bar())).len(), 1);
}

#[test]
fn a_button_with_no_name_is_told_of() {
    let bare = row().size(40, 40).key("bare").on_press("pressed");
    assert_eq!(flaws(LARGE, column().child(bare)), [("a button".to_owned(), Flaw::Nameless)]);
}

#[test]
fn what_is_at_one_size_and_not_another_is_missing_and_its_own_size_comes_back() {
    let mut ui = Ui::new(LARGE, component(shared_if_wide, ()));
    let problems = ui.review_at([LARGE, SMALL]);
    let [Problem { flaw: Flaw::Missing, size: SMALL, key: Some(key), .. }] = &problems[..] else {
        panic!("{problems:?}")
    };
    assert_eq!(key, "share");
    assert_eq!(problems[0].to_string(), "at 200×100, button \"share\" (key \"share\") is missing");
    assert_eq!(ui.size(), LARGE);
}

#[test]
fn in_view_is_only_what_shows_without_scrolling() {
    let page = scroll().fill().children([button("one"), button("two"), button("three"), button("four")]);
    let mut ui = Ui::new(SMALL, page);
    assert_eq!(["one", "three", "four", "none"].map(|key| ui.in_view(key)), [true, true, false, false]);
}

#[test]
fn a_page_that_goes_on_changing_is_told_of() {
    assert_eq!(flaws(LARGE, component(counting, ())), [("the page".to_owned(), Flaw::Restless)]);
}
