//! A part of the page that's on something else's picture.

use guipui::access::AccessAction;
use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, panel, picture, row, scroll, stack, text};
use guipui::event::{Direction, Event, Key, PointerEvent, PointerId, PointerKind};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::display::{DrawCommand, Hints};
use guipui::paint::panel::Panel;
use guipui::paint::picture::{Picture, Shows, WHOLE};
use guipui::paint::projection::Projection;
use guipui::paint::{Color, Transform};
use guipui::style::{Float, Length};
use guipui::ui::{Options, Ui};

const ROOM: Size = Size { width: 400.0, height: 400.0 };

/// A scene, which has the panel from a quarter to three quarters of it each way.
fn world(screen: &Panel) -> Picture {
    let world = Picture::new(());
    seen(&world, screen, 0.25);
    world
}

fn seen(world: &Picture, screen: &Panel, corner: f32) {
    let place = Projection::scale(Point::new(0.5, 0.5)).then(Projection::translate(Point::new(corner, corner)));
    world.set_shows([Shows::flat(&Picture::from(screen), place, WHOLE)]);
}

/// The panel is 800 wide, and shows from 100 to 300.
fn page<M: Clone + 'static>(screen: &Panel, world: &Picture, within: Element<M>) -> Ui<M> {
    Ui::new(ROOM, stack().fill().child(picture(world).fill()).child(panel(screen).child(within)))
}

fn words(commands: &[DrawCommand]) -> Vec<(String, Rect)> {
    let text = |command: &DrawCommand| match command {
        DrawCommand::Text { rect, content, .. } => Some((content.text.to_string(), *rect)),
        _ => None,
    };
    commands.iter().filter_map(text).collect()
}

#[test]
fn what_is_on_it_is_laid_out_in_its_own_size_and_drawn_only_there() {
    let screen = Panel::new(800, 800);
    let mut ui: Ui<()> = page(&screen, &world(&screen), column().key("all").fill().child(text("On it")));
    let drawn = ui.display_list();
    assert!(words(&drawn).is_empty());
    assert_eq!(ui.rect_of("all"), Some(Rect::new(0.0, 0.0, 800.0, 800.0)));
    assert_eq!(words(&screen.shown().commands)[0].0, "On it");
    let before = Picture::from(&screen).revision();
    ui.display_list();
    assert_eq!(Picture::from(&screen).revision(), before, "nothing of it is any different");
    ui.set_root(stack());
    ui.display_list();
    assert!(screen.shown().commands.is_empty(), "it's no longer in the page");
}

#[test]
fn it_is_pressed_where_the_scene_shows_it() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let button = |at: f32| {
        column().absolute().margin(Insets { left: at, top: at, ..Insets::ZERO }).size(80, 80).on_press("pressed")
    };
    let mut ui = page(&screen, &world, stack().fill().child(button(400.0)));
    // 440 of 800 is at 210 of the window.
    assert_eq!(ui.click(Point::new(210.0, 210.0)).messages, ["pressed"]);
    assert!(ui.click(Point::new(250.0, 250.0)).messages.is_empty());
    assert!(ui.click(Point::new(20.0, 20.0)).messages.is_empty());
    seen(&world, &screen, 0.5);
    assert!(ui.click(Point::new(210.0, 210.0)).messages.is_empty());
    assert_eq!(ui.click(Point::new(310.0, 310.0)).messages, ["pressed"], "it's seen somewhere else now");
    world.set_shows([]);
    assert!(ui.click(Point::new(310.0, 310.0)).messages.is_empty(), "nothing shows it");
}

#[test]
fn what_is_over_the_scene_is_in_front_and_one_out_of_reach_is_not_pressed() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let page = |over: bool, reached: bool| {
        let all = column().fill().on_press("panel");
        let scene = picture(&world).fill().on_press("scene");
        let over = over.then(|| column().fill().on_press("over"));
        stack().fill().child(panel(&screen).reached(reached).child(all)).child(scene).children(over)
    };
    let pressed = |over, reached| Ui::new(ROOM, page(over, reached)).click(Point::new(200.0, 200.0)).messages;
    assert_eq!(pressed(false, true), ["panel"]);
    assert_eq!(pressed(true, true), ["over"]);
    assert_eq!(pressed(false, false), ["scene"]);
}

#[test]
fn a_drag_goes_on_past_its_edge_and_by_its_own_measure() {
    let screen = Panel::new(800, 800);
    let pad = column().fill().on_pointer(|event: &PointerEvent| event.local.x);
    let mut ui: Ui<f32> = page(&screen, &world(&screen), pad);
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let down = ui.handle(Event::PointerDown { pointer, position: Point::new(200.0, 200.0), kind });
    let gone = ui.handle(Event::PointerMove { pointer, position: Point::new(350.0, 200.0), kind });
    assert!((down.messages[0] - 400.0).abs() < 0.1 && (gone.messages[0] - 1000.0).abs() < 0.1);
}

#[test]
fn it_scrolls_as_far_as_a_finger_goes_over_it() {
    let screen = Panel::new(800, 800);
    let rows = scroll().key("list").fill().children((0..100).map(|_| column().height(50)));
    let mut ui: Ui<()> = page(&screen, &world(&screen), rows);
    let (pointer, kind) = (PointerId(3), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: Point::new(200.0, 250.0), kind });
    for y in [240.0, 220.0, 200.0] {
        ui.handle(Event::PointerMove { pointer, position: Point::new(200.0, y), kind });
    }
    assert!((ui.scroll_offset("list") - 200.0).abs() < 0.1, "{}", ui.scroll_offset("list"));
}

#[test]
fn one_in_a_scene_that_another_shows_is_pressed_through_both() {
    let screen = Panel::new(800, 800);
    let (inner, outer) = (world(&screen), Picture::new(()));
    let half = Projection::scale(Point::new(0.5, 0.5));
    outer.set_shows([Shows::flat(&inner, half, WHOLE)]);
    // The page moves it all along too.
    let over = Transform { translate: Point::new(100.0, 0.0), ..Transform::default() };
    let all = column().fill().on_press("pressed");
    let page = stack().fill().child(picture(&outer).fill().transform(over)).child(panel(&screen).child(all));
    let mut ui = Ui::new(ROOM, page);
    assert_eq!(ui.click(Point::new(155.0, 55.0)).messages, ["pressed"]);
    assert!(ui.click(Point::new(145.0, 55.0)).messages.is_empty());
}

#[test]
fn it_can_be_on_the_page_itself() {
    let screen = Panel::new(800, 800);
    let all = column().fill().on_press("pressed");
    let page = stack().fill().child(picture(&screen).size(100, 100)).child(panel(&screen).child(all));
    let mut ui = Ui::new(ROOM, page);
    assert_eq!(ui.click(Point::new(50.0, 50.0)).messages, ["pressed"]);
    assert!(ui.click(Point::new(150.0, 50.0)).messages.is_empty());
}

#[test]
fn what_floats_and_hints_stay_on_it() {
    let screen = Panel::new(800, 800);
    let menu = column().key("menu").size(200, 100).float(Float::below()).child(text("Menu"));
    let button = column()
        .absolute()
        .margin(Insets { left: 700.0, top: 400.0, ..Insets::ZERO })
        .size(80, 40)
        .on_press(())
        .hint("About it")
        .child(menu);
    let mut ui: Ui<()> = page(&screen, &world(&screen), stack().fill().child(button));
    ui.set_hints(Some(Hints { delay: 0.0, ..Hints::default() }));
    ui.hover(Point::new(100.0 + 740.0 / 4.0, 100.0 + 420.0 / 4.0));
    ui.tick(0.1);
    let menu = ui.rect_of("menu").unwrap();
    assert!(menu.y >= 440.0 && menu.right() <= 800.0, "{menu:?}");
    assert!(words(&ui.display_list()).is_empty());
    let shown = words(&screen.shown().commands);
    let place = |said: &str| shown.iter().find(|(words, _)| words == said).unwrap_or_else(|| panic!("no {said}")).1;
    assert!(place("Menu").y >= 440.0 && place("About it").y >= 440.0 && place("About it").right() <= 800.0);
}

#[test]
fn arrows_and_dialogs_keep_to_where_the_focus_is() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let button = |key: &'static str| column().key(key).size(60, 30).focusable(true).on_press(key);
    let page = |open: bool| {
        let dialog = open.then(|| column().key("dialog").focus_scope().float(Float::screen()).child(button("yes")));
        let on = column().child(button("one")).child(button("two")).children(dialog);
        let beside = column().child(button("page")).child(button("below"));
        stack().fill().child(picture(&world).fill()).child(beside).child(panel(&screen).child(on))
    };
    let mut ui = Ui::new(ROOM, page(false));
    ui.focus_key("one");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("two"));
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("two"), "the page is no further down");
    ui.set_root(page(true));
    ui.arrivals();
    assert_eq!(ui.focused_key().as_deref(), Some("yes"));
    assert_eq!(ui.click(Point::new(30.0, 15.0)).messages, ["page"], "only the panel waits for an answer");
    let told = ui.access_tree();
    let blocked = |key: &str| told.iter().find(|node| node.key.as_deref() == Some(key)).unwrap().blocked;
    assert_eq!(["page", "one", "yes"].map(blocked), [false, true, false]);
    ui.set_root(page(false));
    ui.focus_key("page");
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("below"));
}

#[test]
fn it_can_be_used_by_what_has_no_pointer_while_nothing_shows_it() {
    let screen = Panel::new(800, 800);
    let world = Picture::new(());
    let fields = column().child(input("").key("name").on_change(|typed: &str| typed.to_owned()));
    let fields = fields.child(column().key("go").size(50, 50).focusable(true).on_press("went".to_owned()));
    let mut ui: Ui<String> = page(&screen, &world, fields);
    ui.focus_key("name");
    assert_eq!(ui.handle(Event::Text("a".into())).messages, ["a"]);
    let id = ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some("go")).unwrap().id;
    let done = ui.perform(id, &AccessAction::Activate).unwrap();
    assert_eq!(done.messages, ["went"]);
}

#[test]
fn what_goes_by_under_a_still_pointer_is_hovered() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let button = column().key("button").size(80, 80).on_hover(|over: bool| over);
    let mut ui = page(&screen, &world, stack().fill().child(button));
    ui.hover(Point::new(210.0, 210.0));
    assert!(ui.tick(0.1).is_empty());
    seen(&world, &screen, 0.5);
    assert!(ui.needs_frame());
    assert_eq!(ui.tick(0.1), [true]);
    ui.display_list();
    assert!(!ui.needs_frame());
}

fn telling(cx: &mut Cx, _: &()) -> Element<()> {
    let Size { width, height } = cx.screen();
    text(format!("{width} by {height}, and {}", cx.context::<u8>().map_or(0, |handed| *handed)))
}

#[test]
fn it_has_what_is_handed_down_and_a_screen_of_its_own() {
    let screen = Panel::new(800, 500);
    let world = world(&screen);
    let mut ui: Ui<()> =
        Ui::new(ROOM, stack().provide(7u8).child(picture(&world)).child(panel(&screen).child(component(telling, ()))));
    ui.display_list();
    assert_eq!(words(&screen.shown().commands)[0].0, "800 by 500, and 7");
}

#[test]
fn a_change_of_it_changes_what_shows_it() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let shown = |color: Color| column().fill().background(color);
    let mut ui: Ui<()> = page(&screen, &world, shown(Color::WHITE));
    ui.display_list();
    Picture::from(&screen).changes().shown_in(&world);
    let before = world.revision();
    ui.set_root(stack().child(picture(&world)).child(panel(&screen).child(shown(Color::BLACK))));
    ui.display_list();
    assert!(world.revision() > before);
}

fn at(size: f32, corner: f32) -> Projection {
    Projection::scale(Point::new(size, size)).then(Projection::translate(Point::new(corner, corner)))
}

fn all(said: &'static str) -> Element<&'static str> {
    column().fill().on_press(said)
}

#[test]
fn the_one_in_front_is_pressed_whichever_is_written_first() {
    let (back, front) = (Panel::new(100, 100), Panel::new(100, 100));
    let world = Picture::new(());
    world.set_shows([&back, &front].map(|shown| Shows::flat(&Picture::from(shown), at(0.5, 0.25), WHOLE)));
    let on = |screen: &Panel, said: &'static str| panel(screen).child(all(said));
    let page = stack().fill().child(picture(&world).fill()).child(on(&back, "back")).child(on(&front, "front"));
    assert_eq!(Ui::new(ROOM, page).click(Point::new(200.0, 200.0)).messages, ["front"]);
}

#[test]
fn a_scene_that_shows_itself_has_its_panel_pressed_where_it_is() {
    let screen = Panel::new(100, 100);
    let world = Picture::new(());
    let mirrors = (0..40).map(|_| Shows::flat(&world, at(0.5, 0.5), WHOLE));
    world.set_shows([Shows::flat(&Picture::from(&screen), at(0.4, 0.0), WHOLE)].into_iter().chain(mirrors));
    assert_eq!(page(&screen, &world, all("pressed")).click(Point::new(80.0, 80.0)).messages, ["pressed"]);
}

#[test]
fn only_the_part_that_shows_is_pressed_and_a_drag_goes_on_past_it() {
    let screen = Panel::new(100, 100);
    let (inner, outer) = (Picture::new(()), Picture::new(()));
    let left = Rect::new(0.0, 0.0, 0.5, 1.0);
    inner.set_shows([Shows::flat(&Picture::from(&screen), at(1.0, 0.5), left)]);
    outer.set_shows([Shows::flat(&inner, at(0.5, 0.0), WHOLE)]);
    let mut ui = page(&screen, &outer, all("pressed"));
    assert_eq!(ui.click(Point::new(150.0, 150.0)).messages, ["pressed"]);
    assert!(ui.click(Point::new(150.0, 250.0)).messages.is_empty(), "past what shows it");
    inner.set_shows([Shows::flat(&Picture::from(&screen), at(0.5, 0.0), left)]);
    assert_eq!(ui.click(Point::new(40.0, 40.0)).messages, ["pressed"]);
    assert!(ui.click(Point::new(60.0, 40.0)).messages.is_empty(), "that half of it isn't there");
}

#[test]
fn it_is_pressed_however_large_the_units_of_its_scene_are() {
    let screen = Panel::new(800, 800);
    for units in [1e-4, 1.0, 1e6] {
        let world = Picture::new(());
        let place = Projection(at(0.5, 0.25).0.map(|entry| entry * units));
        world.set_shows([Shows::flat(&Picture::from(&screen), place, WHOLE)]);
        assert_eq!(
            page(&screen, &world, all("pressed")).click(Point::new(200.0, 200.0)).messages,
            ["pressed"],
            "{units}"
        );
    }
}

#[test]
fn a_menu_open_on_it_is_no_matter_to_the_page() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let menu = |key: &'static str, closes: &'static str| {
        column().key(key).size(60, 60).float(Float::below()).on_dismiss(closes).child(all("item"))
    };
    let open = |opens: bool| {
        let beside = column().size(20, 20).on_press("button").children(opens.then(|| menu("page's", "page's closes")));
        let on = column().size(20, 20).child(menu("panel's", "panel's closes"));
        Ui::new(
            ROOM,
            stack().fill().child(picture(&world).fill()).child(column().child(beside)).child(panel(&screen).child(on)),
        )
    };
    let mut ui = open(false);
    assert_eq!(ui.click(Point::new(10.0, 10.0)).messages, ["button"]);
    assert!(!ui.claims(Point::new(390.0, 10.0)) && ui.claims(Point::new(290.0, 290.0)));
    assert_eq!(ui.click(Point::new(290.0, 290.0)).messages, ["panel's closes"]);
    assert_eq!(ui.handle(Event::Back).messages, ["panel's closes"]);
    let mut ui = open(true);
    let item = ui.rect_of("page's").unwrap().center();
    assert_eq!(ui.click(item).messages, ["item"]);
    assert_eq!(ui.click(Point::new(390.0, 10.0)).messages, ["page's closes"]);
    assert_eq!(ui.handle(Event::Back).messages, ["page's closes"]);
    world.set_shows([]);
    assert!(!open(false).is_open(), "nothing shows it");
}

#[test]
fn a_menu_that_shows_the_scene_stays_as_what_is_in_that_is_pressed() {
    let screen = Panel::new(800, 800);
    let menu = column().fill().float(Float::screen()).on_dismiss("closed").child(picture(world(&screen)).fill());
    let mut ui = Ui::new(ROOM, stack().fill().child(column().child(menu)).child(panel(&screen).child(all("pressed"))));
    assert_eq!(ui.click(Point::new(200.0, 200.0)).messages, ["pressed"]);
}

#[test]
fn a_dialog_on_it_leaves_someone_on_the_page_be() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let page = |open: bool| {
        let dialog = open.then(|| column().focus_scope().float(Float::screen()).child(input("").key("answer")));
        let fields = column().child(input("").key("first")).child(input("").key("second"));
        stack()
            .fill()
            .child(picture(&world).fill())
            .child(fields)
            .child(panel(&screen).child(column().children(dialog)))
    };
    let mut ui: Ui<()> = Ui::new(ROOM, page(false));
    ui.focus_key("first");
    ui.set_root(page(true));
    assert_eq!(ui.focused_key().as_deref(), Some("first"));
    ui.focus_key("second");
    ui.set_root(page(false));
    assert_eq!(ui.focused_key().as_deref(), Some("second"));
}

#[test]
fn what_asks_for_the_focus_on_it_has_it() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let field = |there: bool| column().children(there.then(|| input("").key("field").autofocus()));
    let mut ui: Ui<()> = page(&screen, &world, field(false));
    ui.display_list();
    ui.set_root(stack().fill().child(picture(&world).fill()).child(panel(&screen).child(field(true))));
    assert_eq!(ui.focused_key().as_deref(), Some("field"));
}

#[test]
fn tab_goes_through_it_where_it_is_written_while_it_shows() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let button = |key: &'static str| column().key(key).size(20, 20).focusable(true).on_press(key);
    let on = column().child(button("on")).child(button("it"));
    let scene = picture(&world).size(200, 200);
    let options = Options { tab_moves_focus: true, ..Options::default() };
    let page = column().child(button("before")).child(panel(&screen).child(on)).child(button("after")).child(scene);
    let mut ui = Ui::new(ROOM, page).with_options(options);
    let mut went = |times: usize, key: Key| -> Vec<String> {
        (0..times).filter_map(|_| ui.handle(Event::Key(key)).consumed.then(|| ui.focused_key())?).collect()
    };
    assert_eq!(went(5, Key::Tab), ["before", "on", "it", "after", "before"]);
    world.set_shows([]);
    assert_eq!(went(2, Key::Tab), ["after", "before"]);
}

#[test]
fn a_wheel_and_a_finger_scroll_what_it_is_seen_in() {
    let screen = Panel::new(100, 100);
    let world = world(&screen);
    let side = |key: &'static str| scroll().key(key).size(200, 200);
    let seen = side("seen").child(picture(&world).size(200, 200)).child(column().height(500));
    let written = side("written").child(panel(&screen).child(all("pressed"))).child(column().height(700));
    let mut ui = Ui::new(ROOM, row().child(seen).child(written));
    ui.handle(Event::Scroll { position: Point::new(100.0, 100.0), delta: Point::new(0.0, 30.0) });
    assert_eq!((ui.scroll_offset("seen"), ui.scroll_offset("written")), (30.0, 0.0));
    let (pointer, kind) = (PointerId(3), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: Point::new(100.0, 90.0), kind });
    for y in [80.0, 60.0, 40.0] {
        ui.handle(Event::PointerMove { pointer, position: Point::new(100.0, y), kind });
    }
    assert!(ui.scroll_offset("seen") > 30.0 && ui.scroll_offset("written") == 0.0);
}

#[test]
fn another_interface_can_take_it_over_and_it_goes_with_the_last() {
    let screen = Panel::new(100, 100);
    let with = |said: &'static str| Ui::<()>::new(ROOM, stack().child(panel(&screen).child(text(said))));
    let (mut one, mut other) = (with("one"), with("other"));
    one.display_list();
    one.set_root(stack());
    other.display_list();
    one.display_list();
    assert_eq!(words(&screen.shown().commands)[0].0, "other");
    drop(other);
    assert!(screen.shown().commands.is_empty());

    let itself = Panel::new(100, 100);
    let mut ui: Ui<()> = Ui::new(ROOM, stack().child(panel(&itself).child(picture(&itself).size(50, 50))));
    ui.display_list();
    let held = Picture::from(&itself).unheld();
    drop((ui, itself));
    assert!(held.held().is_none(), "it's kept by what's on it");
}

#[test]
fn a_still_pointer_is_looked_for_again_after_a_press_and_as_it_goes_out_of_reach() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let page = |reached: bool| {
        let on = column().fill().on_hover(|over: bool| if over { "over" } else { "out" }).on_press("pressed");
        stack().fill().child(picture(&world).fill()).child(panel(&screen).reached(reached).child(on))
    };
    let (pointer, kind, position) = (PointerId::MOUSE, PointerKind::Mouse, Point::new(200.0, 200.0));
    let mut ui = Ui::new(ROOM, page(true));
    assert_eq!(ui.hover(position).messages, ["over"]);
    ui.handle(Event::PointerDown { pointer, position, kind });
    world.set_shows([]);
    ui.tick(0.1);
    ui.handle(Event::PointerUp { pointer, position });
    assert_eq!(ui.tick(0.1), ["out"]);
    seen(&world, &screen, 0.25);
    assert_eq!(ui.tick(0.1), ["over"]);
    ui.set_root(page(false));
    assert_eq!(ui.tick(0.1), ["out"]);
}

#[test]
fn tab_goes_from_a_dialog_to_a_panel_in_it_and_back() {
    let screen = Panel::new(800, 800);
    let button = |key: &'static str| column().key(key).size(20, 20).focusable(true).on_press(key);
    let within = [button("yes"), picture(world(&screen)).size(100, 100), panel(&screen).child(button("on"))];
    let dialog = column().focus_scope().float(Float::screen()).children(within);
    let page = column().child(button("page")).child(dialog);
    let mut ui = Ui::new(ROOM, page).with_options(Options { tab_moves_focus: true, ..Options::default() });
    let went: Vec<_> = (0..3)
        .filter_map(|_| {
            ui.handle(Event::Key(Key::Tab));
            ui.focused_key()
        })
        .collect();
    assert_eq!(went, ["on", "yes", "on"]);
}

#[test]
fn one_that_is_off_the_screen_leaves_another_to_be_pressed() {
    let screen = Panel::new(100, 100);
    let world = Picture::new(());
    let shown = |corner: f32, part: Rect| Shows::flat(&Picture::from(&screen), at(0.5, corner), part);
    for hidden in [shown(2.0, WHOLE), shown(0.25, Rect::ZERO)] {
        world.set_shows([shown(0.25, WHOLE), hidden.clone()]);
        assert_eq!(page(&screen, &world, all("pressed")).click(Point::new(200.0, 200.0)).messages, ["pressed"]);
    }
}

#[test]
fn dialogs_on_the_page_and_on_it_each_give_the_focus_back() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let page = |asks: bool, asks_there: bool| {
        let dialog = |asks: bool, key: &'static str| {
            asks.then(|| column().focus_scope().float(Float::screen()).child(input("").key(key)))
        };
        let fields = column().child(input("").key("first")).child(input("").key("second"));
        let there = column().child(input("").key("there")).children(dialog(asks_there, "answer there"));
        let fields = fields.children(dialog(asks, "answer"));
        stack().fill().child(picture(&world).fill()).child(fields).child(panel(&screen).child(there))
    };
    let mut ui: Ui<()> = Ui::new(ROOM, page(false, false));
    let mut after = |key: Option<&str>, asks: bool, asks_there: bool| {
        key.map(|key| ui.focus_key(key));
        ui.set_root(page(asks, asks_there));
        ui.focused_key()
    };
    assert_eq!(after(Some("first"), true, false).as_deref(), Some("answer"));
    assert_eq!(after(None, true, true).as_deref(), Some("answer"));
    assert_eq!(after(None, false, true).as_deref(), Some("first"));
    assert_eq!(after(None, false, false).as_deref(), Some("first"));
    assert_eq!(after(Some("there"), false, true).as_deref(), Some("answer there"));
    assert_eq!(after(None, true, true).as_deref(), Some("answer"));
    assert_eq!(after(None, true, false).as_deref(), Some("answer"));
    assert_eq!(after(None, false, false).as_deref(), Some("there"));
}

#[test]
fn a_dialog_gives_the_focus_back_to_what_had_it_whatever_was_pressed_meanwhile() {
    let page = |open: bool| {
        let dialog = open.then(|| column().focus_scope().float(Float::screen()).child(input("").key("answer")));
        column().child(input("").key("first")).child(input("").key("second")).children(dialog)
    };
    let mut ui: Ui<()> = Ui::new(ROOM, page(false));
    ui.focus_key("first");
    ui.set_root(page(true));
    let second = ui.rect_of("second").unwrap();
    ui.click(Point::new(second.x + 2.0, second.y + 2.0));
    assert_eq!(ui.focused_key().as_deref(), Some("second"));
    ui.set_root(page(false));
    assert_eq!(ui.focused_key().as_deref(), Some("first"));
}

#[test]
fn an_item_is_dragged_with_what_floats_from_it() {
    let screen = Panel::new(800, 800);
    let badge = || column().float(Float::below()).child(text("badge"));
    let card = column().size(200, 200).drag_item("card").child(text("card").child(badge())).child(badge());
    let world = world(&screen);
    let above = (0..30).map(|_| column());
    let scene = stack().fill().children(above).child(picture(&world).fill());
    let mut ui: Ui<()> = Ui::new(ROOM, scene.child(panel(&screen).child(column().child(card))));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position: Point::new(110.0, 110.0), kind });
    ui.handle(Event::PointerMove { pointer, position: Point::new(180.0, 180.0), kind });
    ui.display_list();
    let drawn = words(&screen.shown().commands);
    assert!(drawn.iter().filter(|(word, _)| word == "badge").count() >= 2, "{drawn:?}");
}

#[test]
fn what_moves_onto_it_is_measured_by_it() {
    let screen = Panel::new(800, 800);
    let world = world(&screen);
    let wide = || column().key("wide").width(Length::Screen(0.5)).height(10);
    let page = |there: bool, screen: &Panel| -> Element<()> {
        let (here, on) = if there { (None, Some(wide())) } else { (Some(wide()), None) };
        let page = stack().fill().child(picture(&world).fill()).child(column().children(here));
        page.child(panel(screen).child(column().children(on)))
    };
    let mut ui = Ui::new(ROOM, page(false, &screen));
    let mut wide_as = |there: bool, screen: &Panel| {
        ui.set_root(page(there, screen));
        ui.rect_of("wide").unwrap().width
    };
    assert_eq!(wide_as(false, &screen), 200.0);
    assert_eq!(wide_as(true, &screen), 400.0);
    assert_eq!(wide_as(true, &Panel::new(600, 800)), 300.0);
    assert_eq!(wide_as(false, &screen), 200.0);
}

#[test]
fn a_scene_that_changed_by_itself_still_knows_its_panels_when_the_page_is_made_again() {
    let screen = Panel::new(800, 800);
    let scene = world(&screen);
    let made =
        |scene: &Picture| stack().fill().child(picture(scene).fill()).child(panel(&screen).child(all("pressed")));
    let mut ui = Ui::new(ROOM, made(&scene));
    ui.display_list();
    scene.changed();
    // It's equal to the other, and hasn't been drawn yet.
    ui.set_root(made(&Picture::new(())));
    assert_eq!(ui.click(Point::new(200.0, 200.0)).messages, ["pressed"]);
    scene.changed();
    ui.set_root(made(&Picture::new(())));
    assert_eq!(ui.click(Point::new(200.0, 200.0)).messages, ["pressed"]);
}
