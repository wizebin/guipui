use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, input, scroll, text};
use guipui::event::{Direction, Event, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::text::commands::TextCommand;
use guipui::ui::Ui;
use guipui_widgets::dock::{Dock, DockProps, Panel, dock};

fn counter(cx: &mut Cx, _: &()) -> Element<()> {
    let count = cx.state("count", || 0);
    text(format!("count {}", count.get())).key("count").on_press(count.update(|count| *count += 1))
}

fn page(cx: &mut Cx, _: &u8) -> Element<()> {
    let layout = cx.state("layout", || Dock::row([(1.0, Dock::tabs(["one", "two"])), (1.0, Dock::tabs(["three"]))]));
    let panels = vec![
        Panel::new("one", "One", component(counter, ())),
        Panel::new("two", "Two", text("second")),
        Panel::new("three", "Three", text("third")).closes(),
    ];
    let props = DockProps {
        name: "dock".into(),
        layout: layout.get().clone(),
        panels,
        on_change: Callback::Set(layout.setter()),
    };
    column().size(805, 400).child(dock(props))
}

fn ui() -> Ui<()> {
    Ui::new(Size::new(805.0, 400.0), component(page, 0))
}

fn drag(ui: &mut Ui<()>, from: Point, to: Point) {
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    ui.handle(Event::PointerDown { pointer, position: from, kind });
    for part in [0.5, 1.0] {
        let position = Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part);
        ui.handle(Event::PointerMove { pointer, position, kind });
        ui.display_list();
    }
    ui.handle(Event::PointerUp { pointer, position: to });
}

#[test]
fn a_tab_dragged_to_a_side_becomes_a_panel_and_keeps_its_state() {
    let mut ui = ui();
    ui.click_key("count");
    assert!(ui.visible_texts().contains(&"count 1".to_owned()));
    let tab = ui.rect("dock-tab-one").center();
    drag(&mut ui, tab, Point::new(600.0, 390.0));
    let (moved, third) = (ui.rect("dock-panel-one"), ui.rect("dock-panel-three"));
    assert!(moved.x > 400.0 && moved.y > third.bottom(), "{moved:?} is under {third:?}");
    assert!(ui.visible_texts().contains(&"count 1".to_owned()), "{:?}", ui.visible_texts());
    assert!(ui.visible_texts().contains(&"second".to_owned()));
    let (tab, onto) = (ui.rect("dock-tab-one").center(), ui.rect("dock-tab-two"));
    drag(&mut ui, tab, Point::new(onto.x + 2.0, onto.center().y));
    assert!(ui.rect("dock-tab-one").x < ui.rect("dock-tab-two").x);
    assert_eq!(ui.rect("dock-panel-three").height, 366.0, "the split went with it");
    assert!(ui.visible_texts().contains(&"count 1".to_owned()));
}

#[test]
fn a_tab_whose_drag_is_taken_away_stays_where_it_was() {
    let mut ui = ui();
    let (from, to) = (ui.rect("dock-tab-one").center(), Point::new(600.0, 390.0));
    let (before, pointer, kind) = (ui.rect("dock-panel-one"), PointerId(4), PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position: from, kind });
    ui.handle(Event::PointerMove { pointer, position: to, kind });
    ui.display_list();
    ui.handle(Event::PointerCancel { pointer });
    assert_eq!(ui.rect("dock-panel-one"), before);
}

#[test]
fn a_press_shows_a_tab_and_a_drop_outside_or_back_changes_nothing() {
    let mut ui = ui();
    ui.click_key("dock-tab-two");
    assert!(ui.visible_texts().contains(&"second".to_owned()));
    let tab = ui.rect("dock-tab-three").center();
    drag(&mut ui, tab, Point::new(900.0, 900.0));
    assert!(ui.rect("dock-tab-three").x > 400.0);
    ui.click_key("dock-close-three");
    assert_eq!(ui.rect("dock-panel-two").width, 805.0);
}

#[test]
fn lines_are_moved_by_dragging_and_by_keys() {
    let mut ui = ui();
    let line = ui.rect("dock-line-[]-1");
    drag(&mut ui, line.center(), Point::new(201.0, 100.0));
    let narrow = ui.rect("dock-panel-one").width;
    assert!((narrow - 200.0).abs() < 2.0, "{narrow}");
    ui.focus_key("dock-line-[]-1");
    ui.handle(Event::Nav(Direction::Right));
    assert!(ui.rect("dock-panel-one").width > narrow + 20.0);
}

#[test]
fn a_tab_s_menu_does_the_same_without_dragging() {
    let mut ui = ui();
    ui.focus_key("dock-tab-two");
    ui.handle(Event::Menu);
    let split = ui.visible_texts();
    assert!(split.contains(&"Split down".to_owned()) && split.contains(&"Join Three".to_owned()), "{split:?}");
    ui.activate_role(Role::MenuItem, "Split down");
    assert!(ui.rect("dock-panel-two").y > ui.rect("dock-panel-one").bottom());
}

fn editor(cx: &mut Cx, _: &()) -> Element<()> {
    let words = cx.state("words", String::new);
    let write = words.setter();
    let lines = (0..60).map(|line| text(format!("line {line}")).height(20));
    column()
        .expand(1)
        .child(input(words.get()).key("field").autofocus().on_change(move |text| write.set(text.to_owned())))
        .child(scroll().key("lines").expand(1).children(lines))
}

fn written(cx: &mut Cx, _: &u8) -> Element<()> {
    let layout = cx.state("layout", || Dock::tabs(["written", "other"]));
    let panels = vec![
        Panel::new("written", "Written", component(editor, ())).closes(),
        Panel::new("other", "Other", component(counter, ())),
    ];
    let shown = dock(DockProps::new("dock", layout.get().clone(), panels, Callback::Set(layout.setter())));
    let again = text("again").key("again").on_press(layout.set(Dock::tabs(["written", "other"])));
    column().size(400, 400).child(again).child(shown)
}

#[test]
fn a_tab_behind_another_keeps_what_was_typed_scrolled_and_undone() {
    let mut ui = Ui::new(Size::new(400.0, 400.0), component(written, 0));
    assert!(ui.find("count").is_none(), "one that hasn't been opened isn't made");
    ui.type_text("kept");
    let middle = ui.rect("lines").center();
    ui.scroll_by(middle, 200.0);
    ui.run(0.5);
    let scrolled = ui.scroll_offset("lines");
    assert!(scrolled > 100.0, "{scrolled}");
    let before = ui.visible_texts();
    ui.click_key("dock-tab-other");
    let behind = ui.visible_texts();
    assert!(behind.contains(&"count 0".to_owned()) && !behind.contains(&"kept".to_owned()), "{behind:?}");
    assert!(ui.access_tree().iter().all(|node| node.key.as_deref() != Some("field")));
    ui.type_text("lost");
    ui.click_key("count");
    ui.click_key("dock-tab-written");
    assert_eq!((ui.visible_texts(), ui.scroll_offset("lines")), (before, scrolled));
    ui.type_text("!");
    assert!(
        ui.visible_texts().contains(&"kept!".to_owned()),
        "its field has the focus again: {:?}",
        ui.visible_texts()
    );
    ui.run_text_command(TextCommand::Undo);
    ui.run_text_command(TextCommand::Undo);
    assert!(!ui.visible_texts().iter().any(|words| words.contains("kept")), "{:?}", ui.visible_texts());
    ui.click_key("dock-tab-other");
    assert!(ui.visible_texts().contains(&"count 1".to_owned()));
}

#[test]
fn a_closed_tab_is_forgotten() {
    let mut ui = Ui::new(Size::new(400.0, 400.0), component(written, 0));
    ui.type_text("gone");
    ui.click_key("dock-close-written");
    ui.click_key("again");
    assert!(!ui.visible_texts().contains(&"gone".to_owned()));
}
