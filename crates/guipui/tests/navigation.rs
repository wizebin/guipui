use guipui::element::{Element, column, row, scroll, stack, text, tiled};
use guipui::event::{Direction, Event, PointerId, PointerKind};
use guipui::geometry::{Axis, Insets, Point, Rect, Size};
use guipui::group::{AtEdge, Entry, Group};
use guipui::paint::Color;
use guipui::paint::image::{ImageId, Pixmap, Textures};
use guipui::style::{Align, Length};
use guipui::text::fonts::Fonts;
use guipui::ui::{Options, Ui};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pick(&'static str),
}

fn button(key: &'static str) -> Element<Msg> {
    text(key).key(key).on_press(Msg::Pick(key)).size(80, 30)
}

fn ui(root: Element<Msg>, options: Options) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root).with_options(options)
}

#[test]
fn wrapping_navigation_comes_round_to_the_far_end() {
    let root = column().child(button("a")).child(button("b")).child(button("c"));
    let mut wraps = ui(root.clone(), Options { nav_wraps: true, ..Options::default() });
    wraps.focus_key("c");
    wraps.nav(Direction::Down);
    assert_eq!(wraps.focused_key().as_deref(), Some("a"));
    let mut stops = ui(root, Options::default());
    stops.focus_key("c");
    stops.nav(Direction::Down);
    assert_eq!(stops.focused_key().as_deref(), Some("c"));
}

#[test]
fn a_trap_keeps_navigation_inside_and_wraps() {
    let menu = column()
        .key("menu")
        .group(Group::list(Axis::Vertical).ends(Axis::Vertical, AtEdge::Wrap))
        .child(button("attack"))
        .child(button("wait"));
    let mut ui = ui(column().child(button("above")).child(menu).child(button("below")), Options::default());
    ui.focus_key("wait");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("attack"), "wraps instead of leaving");
    ui.nav(Direction::Up);
    assert_eq!(ui.focused_key().as_deref(), Some("wait"));
}

#[test]
fn a_region_with_more_to_show_scrolls_before_focus_leaves_it() {
    let notes = (0..20).map(|line| text(format!("note {line}")));
    let region = scroll().key("region").height(Length::Px(100.0)).child(button("only")).children(notes);
    let mut ui = ui(column().child(region).child(button("after")), Options::default());
    ui.focus_key("only");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("only"));
    assert_eq!(ui.scroll_offset("region"), 40.0);
    for _ in 0..20 {
        ui.nav(Direction::Down);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("after"), "leaves once the region has scrolled to its end");
}

#[test]
fn a_region_is_entered_at_its_near_end() {
    let rows = (0..20).map(|index| {
        button(["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9"][index % 10]).key(format!("row{index}"))
    });
    let region = scroll().key("region").height(Length::Px(120.0)).children(rows);
    let mut ui = ui(column().child(button("top")).child(region), Options::default());
    ui.scroll_by(Point::new(10.0, 100.0), 200.0);
    ui.focus_key("top");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("row0"), "the first row, though it was scrolled away");
    assert_eq!(ui.scroll_offset("region"), 0.0);
}

#[test]
fn focus_can_follow_the_pointer() {
    let root = column().child(button("a")).child(button("b"));
    let mut ui = ui(root, Options { focus_follows_pointer: true, ..Options::default() });
    let over_b = ui.point_on("b");
    ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position: over_b, kind: PointerKind::Mouse });
    assert_eq!(ui.focused_key().as_deref(), Some("b"));
    let over_a = ui.point_on("a");
    ui.click(over_a);
    assert_eq!(ui.focused_key().as_deref(), Some("a"));
}

#[test]
fn hosts_can_query_and_press_by_key() {
    let mut ui = ui(stack().child(button("a").align_x(Align::End).align_y(Align::End)), Options::default());
    assert_eq!(ui.activate_key("a").messages, vec![Msg::Pick("a")]);
    assert!(!ui.activate_key("missing").consumed);
    assert!(ui.claims(Point::new(390.0, 290.0)));
    assert!(!ui.claims(Point::new(10.0, 10.0)), "empty space lets the pointer through");
    let focusables = ui.focusables();
    assert_eq!(focusables.len(), 1);
    assert_eq!(focusables[0].1, Rect::new(320.0, 270.0, 80.0, 30.0));
}

#[test]
fn the_focused_region_scrolls_on_its_own() {
    let rows =
        |name: &'static str| {
            scroll().key(name).height(Length::Px(100.0)).children((0..20).map(move |index| {
                text(format!("{name} {index}")).key(format!("{name}{index}")).on_press(Msg::Pick(name))
            }))
        };
    let mut ui = ui(row().child(rows("left").expand(1)).child(rows("right").expand(1)), Options::default());
    ui.scroll_focused(30.0);
    assert_eq!((ui.scroll_offset("left"), ui.scroll_offset("right")), (30.0, 30.0), "all of them with nothing focused");
    ui.focus_key("right2");
    ui.scroll_focused(30.0);
    assert_eq!((ui.scroll_offset("left"), ui.scroll_offset("right")), (30.0, 60.0));
}

#[test]
fn aspect_ratios_fill_in_the_missing_side() {
    let root = column().child(column().key("logo").height(Length::Parent(0.5)).aspect(2.0).align_x(Align::Center));
    let mut ui = ui(root, Options::default());
    assert_eq!(ui.rect("logo"), Rect::new(50.0, 0.0, 300.0, 150.0));
    let mut stacked = self::ui(
        stack().child(column().key("logo").width(Length::Px(100.0)).aspect(4.0).center_self()),
        Options::default(),
    );
    assert_eq!(stacked.rect("logo"), Rect::new(150.0, 137.5, 100.0, 25.0));
}

#[test]
fn tiled_pictures_repeat() {
    let mut checker = Pixmap::picture(2, 2, vec![0; 16]);
    for (index, color) in [[255, 0, 0, 255], [0, 0, 255, 255], [0, 0, 255, 255], [255, 0, 0, 255]].iter().enumerate() {
        checker.data[index * 4..index * 4 + 4].copy_from_slice(color);
    }
    let mut textures = Textures::new();
    textures.insert(ImageId::asset("checker.png"), checker);
    let root = stack::<Msg>()
        .child(tiled("checker.png", Size::new(2.0, 2.0)).size(8, 8).align_x(Align::Start).align_y(Align::Start));
    let pixmap = Ui::new(Size::new(8.0, 8.0), root).render(1.0, &Fonts::new(), &textures);
    assert_eq!(pixmap.pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(pixmap.pixel(1, 0), [0, 0, 255, 255]);
    assert_eq!(pixmap.pixel(6, 6), [255, 0, 0, 255], "it repeats");
    assert_eq!(pixmap.pixel(7, 6), [0, 0, 255, 255]);
}

#[test]
fn box_shadows_sit_under_the_box() {
    let card = column()
        .size(20, 20)
        .background(Color::WHITE)
        .box_shadow(Color::BLACK, Point::new(4.0, 4.0))
        .align_x(Align::Start)
        .align_y(Align::Start);
    let pixmap =
        Ui::new(Size::new(30.0, 30.0), stack::<Msg>().child(card)).render(1.0, &Fonts::new(), &Textures::new());
    assert_eq!(pixmap.pixel(10, 10), [255, 255, 255, 255]);
    assert_eq!(pixmap.pixel(22, 22), [0, 0, 0, 255]);
    assert_eq!(pixmap.pixel(2, 22)[3], 0);
}

#[test]
fn wrapping_round_beats_moving_far_off_to_the_side() {
    let menu = column().child(button("first-tab")).child(button("close"));
    let page = column().gap(40).child(button("top")).child(button("lower"));
    let root = row().gap(200).child(menu).child(page.margin(Insets { top: 40.0, ..Insets::default() }));
    let mut ui = ui(root, Options { nav_wraps: true, ..Options::default() });
    ui.focus_key("close");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("first-tab"));
    ui.focus_key("top");
    ui.nav(Direction::Up);
    assert_eq!(ui.focused_key().as_deref(), Some("lower"));
}

#[test]
fn something_off_to_the_side_is_still_reached_when_nothing_lines_up() {
    let root =
        row().gap(100).child(column().gap(150).child(button("upper")).child(button("lower"))).child(button("side"));
    let mut ui = ui(root, Options { nav_wraps: true, ..Options::default() });
    ui.focus_key("lower");
    ui.nav(Direction::Right);
    assert_eq!(ui.focused_key().as_deref(), Some("side"));
}

#[test]
fn a_region_scrolls_back_to_its_start_before_wrapping_round() {
    let heading = text("heading").height(Length::Px(120.0));
    let rows = (0..8).map(|index| button(["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"][index]));
    let region = scroll().key("region").height(Length::Px(200.0)).child(heading).children(rows);
    let mut ui = ui(column().child(region).child(button("after")), Options { nav_wraps: true, ..Options::default() });
    ui.focus_key("r7");
    for _ in 0..7 {
        ui.nav(Direction::Up);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("r0"));
    assert!(ui.scroll_offset("region") > 0.0, "the heading is still scrolled away");
    while ui.scroll_offset("region") > 0.0 {
        ui.nav(Direction::Up);
        assert_eq!(ui.focused_key().as_deref(), Some("r0"), "scrolls first");
    }
    ui.nav(Direction::Up);
    assert_ne!(ui.focused_key().as_deref(), Some("r0"));
}

#[test]
fn coming_into_a_region_shows_it_from_its_start() {
    let heading = text("heading").height(Length::Px(120.0));
    let rows = (0..8).map(|index| button(["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"][index]));
    let region = scroll().key("region").height(Length::Px(200.0)).child(heading).children(rows);
    let mut ui = ui(column().child(region).child(button("after")), Options { nav_wraps: true, ..Options::default() });
    ui.focus_key("r7");
    ui.focus_key("after");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("r0"));
    assert_eq!(ui.scroll_offset("region"), 0.0, "the heading above the first row shows");
}

fn press(ui: &mut Ui<Msg>, directions: &[Direction]) -> Option<String> {
    for direction in directions {
        ui.nav(*direction);
    }
    ui.focused_key()
}

fn sidebar_and_page(sidebar: Group, page: Group) -> Ui<Msg> {
    let sidebar = column().key("sidebar").group(sidebar).children(["one", "two", "three"].map(button));
    let pair =
        |first, second| row().group(Group::list(Axis::Horizontal)).gap(10.0).child(button(first)).child(button(second));
    let page = column().key("page").group(page).gap(60.0).child(pair("a", "b")).child(pair("c", "d"));
    ui(row().gap(20.0).child(sidebar).child(page), Options { nav_wraps: true, ..Options::default() })
}

#[test]
fn a_list_steps_in_order_and_goes_round_at_ends_that_wrap() {
    let sidebar = Group::list(Axis::Vertical).ends(Axis::Vertical, AtEdge::Wrap);
    let mut ui = sidebar_and_page(sidebar, Group::free());
    ui.focus_key("one");
    assert_eq!(press(&mut ui, &[Direction::Down, Direction::Down]).as_deref(), Some("three"));
    assert_eq!(press(&mut ui, &[Direction::Down]).as_deref(), Some("one"), "round to the top, not off into the page");
    assert_eq!(press(&mut ui, &[Direction::Up]).as_deref(), Some("three"));
}

#[test]
fn an_edge_that_stops_keeps_focus_in_the_group() {
    let sidebar = Group::list(Axis::Vertical).edge(Direction::Right, AtEdge::Stop);
    let mut ui = sidebar_and_page(sidebar, Group::free().edge(Direction::Down, AtEdge::Stop));
    ui.focus_key("two");
    assert_eq!(press(&mut ui, &[Direction::Right]).as_deref(), Some("two"));
    ui.focus_key("c");
    assert_eq!(press(&mut ui, &[Direction::Down]).as_deref(), Some("c"), "the screen wraps, but this group stops");
}

#[test]
fn focus_comes_back_into_a_group_where_it_left() {
    let mut ui = sidebar_and_page(Group::list(Axis::Vertical), Group::free());
    ui.focus_key("three");
    assert_eq!(press(&mut ui, &[Direction::Right]).as_deref(), Some("c"), "the nearest, the first time in");
    assert_eq!(press(&mut ui, &[Direction::Right, Direction::Up]).as_deref(), Some("b"));
    assert_eq!(press(&mut ui, &[Direction::Right]).as_deref(), Some("three"), "round the screen to the sidebar");
    assert_eq!(press(&mut ui, &[Direction::Up, Direction::Up]).as_deref(), Some("one"));
    assert_eq!(press(&mut ui, &[Direction::Right]).as_deref(), Some("b"), "where the page was left");
    assert_eq!(press(&mut ui, &[Direction::Down, Direction::Left]).as_deref(), Some("c"));
    assert_eq!(press(&mut ui, &[Direction::Left]).as_deref(), Some("one"), "and the same for the sidebar");
}

#[test]
fn a_group_can_always_be_entered_at_its_start_or_nearest_member() {
    let mut first = sidebar_and_page(Group::list(Axis::Vertical).entry(Entry::First), Group::free());
    first.focus_key("three");
    assert_eq!(press(&mut first, &[Direction::Right, Direction::Left]).as_deref(), Some("one"));
    let mut nearest = sidebar_and_page(Group::list(Axis::Vertical), Group::free().entry(Entry::Nearest));
    nearest.focus_key("one");
    assert_eq!(press(&mut nearest, &[Direction::Right, Direction::Down]).as_deref(), Some("c"));
    assert_eq!(press(&mut nearest, &[Direction::Left, Direction::Up, Direction::Up]).as_deref(), Some("one"));
    assert_eq!(press(&mut nearest, &[Direction::Right]).as_deref(), Some("a"), "nearest, wherever it was before");
}

#[test]
fn an_edge_can_name_where_it_leads() {
    let page = Group::free().edge(Direction::Down, AtEdge::to("sidebar")).edge(Direction::Up, AtEdge::to("two"));
    let mut ui = sidebar_and_page(Group::list(Axis::Vertical).entry(Entry::First), page);
    ui.focus_key("d");
    assert_eq!(press(&mut ui, &[Direction::Down]).as_deref(), Some("one"), "a group is entered by its own rule");
    ui.focus_key("a");
    assert_eq!(press(&mut ui, &[Direction::Up]).as_deref(), Some("two"), "an element is gone to directly");
}

#[test]
fn groups_inside_a_group_are_stepped_between_as_one() {
    let page = Group::list(Axis::Vertical).edge(Direction::Right, AtEdge::Stop);
    let mut ui = sidebar_and_page(Group::list(Axis::Vertical), page);
    ui.focus_key("b");
    assert_eq!(press(&mut ui, &[Direction::Down]).as_deref(), Some("d"), "the row below, at the nearest of its pair");
    assert_eq!(press(&mut ui, &[Direction::Left, Direction::Up]).as_deref(), Some("b"), "back where that row was left");
    assert_eq!(press(&mut ui, &[Direction::Right]).as_deref(), Some("b"), "nothing lies past the end of the row");
}
