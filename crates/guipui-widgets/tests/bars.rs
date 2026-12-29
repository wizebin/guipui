use guipui::access::Role;
use guipui::component::{Cx, component};
use guipui::element::{Element, column, text};
use guipui::geometry::{Insets, Rect, Size};
use guipui::ui::Ui;
use guipui_widgets::bars::{BarItem, BarsProps, bars};
use guipui_widgets::icons::Icon;

const DUO: Size = Size { width: 700.0, height: 500.0 };
const STRIP: Insets = Insets { top: 0.0, right: 84.0, bottom: 34.0, left: 0.0 };
const CLOCK: Rect = Rect { x: 616.0, y: 0.0, width: 84.0, height: 120.0 };
const PHONE: Size = Size { width: 400.0, height: 800.0 };
const PHONE_EDGES: Insets = Insets { top: 50.0, right: 0.0, bottom: 34.0, left: 0.0 };

fn page(cx: &mut Cx, _props: &()) -> Element<&'static str> {
    let safe = cx.safe_area();
    column().key("page").fill().child(text(format!("{} {} {} {}", safe.top, safe.right, safe.bottom, safe.left)))
}

fn app() -> Element<&'static str> {
    let props = BarsProps {
        leading: vec![BarItem::new("Back", Icon::Left, "back")],
        trailing: vec![BarItem::new("More", Icon::More, "more")],
        tabs: vec![BarItem::new("Home", Icon::Grid, "home"), BarItem::new("People", Icon::Person, "people")],
        chosen: Some(0),
        ..BarsProps::new("Notes")
    };
    bars(props, component(page, ()))
}

fn shown(size: Size, edges: Insets, covered: &[Rect]) -> Ui<&'static str> {
    let mut ui = Ui::new(size, app());
    ui.set_fills_edges(true);
    ui.set_safe_area(edges);
    ui.set_covered(covered.to_vec());
    ui
}

#[test]
fn an_ordinary_phone_has_its_tabs_under_the_page() {
    let mut ui = shown(PHONE, PHONE_EDGES, &[]);
    let (page, bar) = (ui.rect("page"), ui.rect("bars"));
    assert_eq!((page.y, page.bottom()), (102.0, bar.y));
    assert_eq!((bar.width, bar.bottom()), (400.0, 800.0));
    assert!(ui.visible_texts().contains(&"0 0 0 0".to_owned()), "{:?}", ui.visible_texts());
    assert_eq!(ui.activate_role(Role::Tab, "People").messages, ["people"]);
}

#[test]
fn a_folding_one_has_them_beside_the_page_under_the_clock() {
    let mut ui = shown(DUO, STRIP, &[CLOCK]);
    let (page, bar) = (ui.rect("page"), ui.rect("bars"));
    assert_eq!((page.right(), bar.x, bar.width), (616.0, 616.0, 84.0));
    let (back, last) = (ui.rect("Back"), ui.rect("People"));
    assert!(back.y >= CLOCK.bottom() && last.bottom() <= 466.0, "{back:?} {last:?}");
    assert!(ui.visible_texts().contains(&"0 0 34 0".to_owned()), "{:?}", ui.visible_texts());
    assert_eq!(ui.activate_role(Role::Tab, "People").messages, ["people"]);
    assert_eq!(ui.activate_role(Role::Button, "Back").messages, ["back"]);
}

#[test]
fn a_clock_at_the_foot_of_the_left_side_leaves_them_the_top() {
    let edges = Insets { left: 84.0, right: 0.0, ..STRIP };
    let mut ui = shown(DUO, edges, &[Rect::new(0.0, 380.0, 84.0, 120.0)]);
    assert_eq!((ui.rect("bars").x, ui.rect("page").x), (0.0, 84.0));
    assert!(ui.rect("People").bottom() <= 380.0, "{:?}", ui.rect("People"));
}

#[test]
fn a_phone_on_its_side_keeps_its_bars_where_they_were() {
    let edges = Insets { top: 0.0, right: 62.0, bottom: 20.0, left: 62.0 };
    let mut ui = shown(Size::new(800.0, 400.0), edges, &[]);
    let (page, bar) = (ui.rect("page"), ui.rect("bars"));
    assert_eq!((page.x, page.right(), bar.width), (62.0, 738.0, 800.0));
}

#[test]
fn a_strip_with_no_room_for_them_all_leaves_them_under_the_page() {
    let mut ui = shown(Size::new(700.0, 260.0), STRIP, &[CLOCK]);
    assert_eq!(ui.rect("bars").width, 700.0);
}

#[test]
fn the_keyboard_covers_the_tabs_and_not_what_is_over_them() {
    let mut phone = shown(PHONE, PHONE_EDGES, &[]);
    phone.set_keyboard(300.0);
    assert_eq!(phone.rect("page").bottom(), 500.0);
    let mut duo = shown(DUO, STRIP, &[CLOCK]);
    duo.set_keyboard(250.0);
    assert_eq!(duo.rect("bars").x, 616.0);
    assert!(duo.rect("Back").bottom() <= 250.0, "{:?}", duo.rect("Back"));
}

#[test]
fn a_strip_whose_clock_isnt_told_of_is_taken_to_have_it_at_the_top() {
    let mut ui = shown(DUO, STRIP, &[]);
    assert!(ui.rect("Back").y >= 174.0, "{:?}", ui.rect("Back"));
}

#[test]
fn buttons_are_right_under_the_clock() {
    for covered in [vec![CLOCK], Vec::new()] {
        let mut ui = shown(DUO, STRIP, &covered);
        let back = ui.rect("Back");
        assert_eq!(back.x + back.width * 0.5, 652.0);
    }
}

#[test]
fn a_bar_is_beside_a_clock_thats_in_a_corner() {
    let edges = Insets { top: 82.0, right: 0.0, bottom: 34.0, left: 0.0 };
    let size = Size::new(669.0, 951.0);
    let mut ui = shown(size, edges, &[Rect::new(530.0, 0.0, 139.0, 82.0)]);
    let back = ui.rect("Back");
    assert_eq!((ui.rect("page").y, back.y + back.height * 0.5), (82.0, 48.0));
    let mut unsaid = shown(size, edges, &[]);
    assert_eq!(unsaid.rect("page").y, 134.0);
    let mut notched = shown(PHONE, Insets { top: 60.0, ..PHONE_EDGES }, &[Rect::new(140.0, 11.0, 120.0, 37.0)]);
    assert_eq!(notched.rect("page").y, 112.0);
}

#[test]
fn a_clock_that_hangs_from_a_corner_has_the_buttons_under_it_and_not_the_page() {
    let edges = Insets { top: 82.0, right: 0.0, bottom: 34.0, left: 0.0 };
    let size = Size::new(951.0, 669.0);
    let camera = Rect::new(885.0, 60.0, 37.0, 37.0);
    let seen = |clock: f32| {
        let mut ui = shown(size, edges, &[camera, Rect::new(867.0, 0.0, 84.0, clock)]);
        let (page, bar, back) = (ui.rect("page"), ui.rect("bars"), ui.rect("Back"));
        assert_eq!((page.y, page.right(), bar.x, back.x + back.width * 0.5), (48.0, 867.0, 867.0, 903.0));
        assert!(back.y > clock && ui.rect("People").bottom() <= 635.0);
        page
    };
    assert_eq!(seen(110.0), seen(177.0), "the page stays put as the clock grows");
    let mut titled = Ui::new(size, bars(BarsProps::new("Notes"), component(page, ())));
    titled.set_fills_edges(true);
    titled.set_safe_area(edges);
    titled.set_covered(vec![Rect::new(867.0, 0.0, 84.0, 110.0)]);
    assert_eq!((titled.rect("page").y, titled.rect("page").right()), (48.0, 867.0));
}

#[test]
fn a_title_alone_leaves_the_strip_to_the_clock() {
    let mut ui = Ui::new(DUO, bars(BarsProps::new("Notes"), component(page, ())));
    ui.set_fills_edges(true);
    ui.set_safe_area(STRIP);
    ui.set_covered(vec![CLOCK]);
    assert_eq!((ui.rect("page").y, ui.rect("page").right()), (40.0, 616.0));
}

#[test]
fn what_waits_in_a_tab_is_a_dot_that_a_screen_reader_says() {
    let marked = |mark: Option<&'static str>| {
        let tabs = vec![BarItem::new("People", Icon::Person, "people").marked(mark)];
        let mut ui = Ui::new(PHONE, bars(BarsProps { tabs, ..BarsProps::new("Notes") }, column()));
        let drawn = ui.display_list().len();
        let node = ui.access_tree().into_iter().find(|node| node.name == "People").unwrap();
        (node.description, drawn)
    };
    let (plain, waiting) = (marked(None), marked(Some("2 new messages")));
    assert_eq!((plain.0, waiting.0.as_deref()), (None, Some("2 new messages")));
    assert!(waiting.1 > plain.1);
}
