use guipui::component::{Cx, component};
use guipui::element::{Element, column, row, text};
use guipui::event::{Direction, Event, Key, Modifiers};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::style::{Align, Float};
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Picked(&'static str),
    Under,
}

fn item(name: &'static str) -> Element<Msg> {
    row().key(name).size(120, 30).on_press(Msg::Picked(name)).child(text(name))
}

fn dropdown(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let open = cx.state("open", || false);
    let close = open.setter();
    let menu = column()
        .key("menu")
        .float(Float::below().gap(4))
        .background(Color::BLACK)
        .focus_scope()
        .on_dismiss(open.set(false))
        .children(["copy", "paste", "delete"].map(|name| item(name).on_press((close.set(false), Msg::Picked(name)))));
    row().key("button").size(100, 30).on_press(open.toggle()).child(text("Edit")).child(open.get().then_some(menu))
}

fn page(left: f32, top: f32) -> Ui<Msg> {
    let clipped = column().size(100, 30).clip().child(component(dropdown, ()));
    let root = guipui::element::stack()
        .size(400, 300)
        .child(column().key("behind").size(400, 300).on_press(Msg::Under))
        .child(column().absolute().margin(guipui::geometry::Insets { left, top, ..Default::default() }).child(clipped))
        .child(row().key("other").absolute().size(40, 20).focusable(true).align_x(Align::End));
    let options = guipui::ui::Options { tab_moves_focus: true, ..Default::default() };
    Ui::new(Size::new(400.0, 300.0), root).with_options(options)
}

#[test]
fn a_float_sits_against_its_parent_clear_of_clips_and_out_of_the_layout() {
    let mut ui = page(20.0, 20.0);
    ui.click_key("button");
    assert_eq!(ui.rect("button"), Rect::new(20.0, 20.0, 100.0, 30.0), "the menu takes no room in the button");
    let menu = ui.find("menu").unwrap();
    assert_eq!(menu.rect, Rect::new(20.0, 54.0, 120.0, 90.0));
    assert_eq!(menu.visible_rect(), menu.rect, "the box that clips the button doesn't clip its menu");
}

#[test]
fn a_float_with_no_room_goes_to_the_other_side_and_stays_on_the_surface() {
    let mut ui = page(330.0, 250.0);
    ui.click_key("button");
    // No room below, so above; and slid left to keep its right edge on the surface.
    assert_eq!(ui.rect("menu"), Rect::new(276.0, 156.0, 120.0, 90.0));
}

#[test]
fn a_float_is_on_top_and_a_press_outside_dismisses_it() {
    let mut ui = page(20.0, 20.0);
    ui.click_key("button");
    assert_eq!(
        ui.click_key("paste").messages,
        [Msg::Picked("paste")],
        "over the button behind, the menu takes the press"
    );
    assert!(ui.find("menu").is_none(), "picking closes it");
    ui.click_key("button");
    let outside = ui.click(Point::new(300.0, 200.0));
    assert!(outside.consumed && outside.messages.is_empty(), "the press that dismisses does nothing else");
    assert!(ui.find("menu").is_none());
    assert_eq!(ui.click(Point::new(300.0, 200.0)).messages, [Msg::Under]);
}

#[test]
fn back_dismisses_the_topmost_float() {
    let mut ui = page(20.0, 20.0);
    ui.click_key("button");
    assert!(ui.handle(Event::Back).consumed);
    assert!(ui.find("menu").is_none());
    assert!(!ui.handle(Event::Back).consumed);
}

#[test]
fn a_focus_scope_takes_focus_keeps_it_and_gives_it_back() {
    let mut ui = page(20.0, 20.0);
    ui.focus_key("button");
    ui.activate();
    assert_eq!(ui.focused_key().as_deref(), Some("copy"), "focus moves into the menu as it opens");
    ui.nav(Direction::Down);
    ui.nav(Direction::Down);
    ui.nav(Direction::Down);
    ui.nav(Direction::Right);
    assert_eq!(ui.focused_key().as_deref(), Some("delete"), "and can't be steered out of it");
    ui.handle(Event::Key(Key::Tab));
    assert_eq!(ui.focused_key().as_deref(), Some("copy"), "Tab comes round inside it");
    ui.handle(Event::Modifiers(Modifiers { shift: true, ..Modifiers::NONE }));
    ui.handle(Event::Key(Key::Tab));
    assert_eq!(ui.focused_key().as_deref(), Some("delete"));
    ui.handle(Event::Back);
    assert_eq!(ui.focused_key().as_deref(), Some("button"), "closing it puts focus back where it was");
}

#[test]
fn tab_walks_everything_in_order_when_nothing_holds_focus_in() {
    let mut ui = page(20.0, 20.0);
    let mut seen = Vec::new();
    for _ in 0..4 {
        ui.handle(Event::Key(Key::Tab));
        seen.push(ui.focused_key().unwrap());
    }
    assert_eq!(seen, ["behind", "button", "other", "behind"]);
}

fn context(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let at = cx.state("at", || None::<Point>);
    let (open, close) = (at.setter(), at.setter());
    let menu =
        at.get().map(|at| column().key("menu").float(Float::at(at)).on_dismiss(close.set(None)).child(item("inspect")));
    column()
        .size(400, 300)
        .child(row().key("row").size(400, 40).on_context(move |at| open.set(Some(at))).child(text("a row")))
        .child(menu)
}

#[test]
fn a_secondary_press_opens_a_menu_where_it_landed() {
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), component(context, ()));
    assert!(!ui.handle(Event::Secondary { position: Point::new(50.0, 200.0) }).consumed, "nothing there opens one");
    assert!(ui.handle(Event::Secondary { position: Point::new(50.0, 20.0) }).consumed);
    assert_eq!(ui.rect("menu"), Rect::new(50.0, 20.0, 120.0, 30.0));
    ui.click(Point::new(390.0, 290.0));
    assert!(ui.find("menu").is_none());
    ui.handle(Event::Secondary { position: Point::new(390.0, 30.0) });
    assert_eq!(ui.rect("menu"), Rect::new(270.0, 30.0, 120.0, 30.0));
}

#[test]
fn the_menu_button_opens_the_focused_elements_menu_for_a_controller() {
    let focusable = |root: Element<Msg>| root;
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), focusable(component(context, ())));
    assert!(!ui.handle(Event::Menu).consumed, "nothing has focus");
    ui.set_root(
        column().size(400, 300).child(
            column()
                .key("holder")
                .on_context(|_| Msg::Picked("opened"))
                .child(row().key("cell").size(100, 40).focusable(true)),
        ),
    );
    ui.focus_key("cell");
    assert_eq!(ui.handle(Event::Menu).messages, [Msg::Picked("opened")]);
}

fn hint_shown(ui: &mut Ui<Msg>) -> Option<String> {
    let commands = ui.display_list();
    let mut words = commands.iter().filter_map(|command| match command {
        guipui::paint::display::DrawCommand::Text { content, .. } => Some(content.text.to_string()),
        _ => None,
    });
    words.find(|words| words.starts_with("Deletes"))
}

#[test]
fn a_hint_shows_once_the_pointer_rests_or_focus_arrives() {
    let bin = row().key("bin").size(40, 40).on_press(Msg::Picked("bin")).hint("Deletes the row for good");
    let root = column().size(400, 300).child(bin).child(row().key("other").size(40, 40).focusable(true));
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), root);
    ui.set_hints(Some(guipui::paint::display::Hints::default()));
    let over = guipui::event::Event::PointerMove {
        pointer: guipui::event::PointerId::MOUSE,
        position: Point::new(20.0, 20.0),
        kind: guipui::event::PointerKind::Mouse,
    };
    ui.handle(over);
    assert_eq!(hint_shown(&mut ui), None, "not at once");
    assert!(ui.needs_frame(), "but it's on its way");
    ui.run(0.6);
    assert!(hint_shown(&mut ui).is_some());
    assert!(!ui.needs_frame(), "and once it's up there's nothing more to draw");
    ui.handle(Event::PointerLeave);
    assert_eq!(hint_shown(&mut ui), None);
    ui.focus_key("bin");
    ui.run(0.6);
    assert!(hint_shown(&mut ui).is_some());
    ui.nav(Direction::Down);
    ui.run(0.6);
    assert_eq!(hint_shown(&mut ui), None);
}

#[test]
fn the_inspector_says_what_is_under_the_pointer() {
    let root = column()
        .size(400, 300)
        .child(row().key("save").size(120, 40).pad(8).on_press(Msg::Picked("save")).child(text("Save")));
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), root);
    let over = guipui::event::Event::PointerMove {
        pointer: guipui::event::PointerId::MOUSE,
        position: Point::new(100.0, 30.0),
        kind: guipui::event::PointerKind::Mouse,
    };
    ui.handle(over.clone());
    let plain = ui.display_list().len();
    ui.set_inspect(true);
    ui.handle(over);
    let commands = ui.display_list();
    assert_eq!(commands.len(), plain + 4, "two outlines, a label's box and its words");
    let said = commands.iter().find_map(|command| match command {
        guipui::paint::display::DrawCommand::Text { content, .. } if content.text.contains("save") => {
            Some(content.text.to_string())
        }
        _ => None,
    });
    assert_eq!(said.as_deref(), Some("save · Button · 120×40 at 0, 0"));
}

#[test]
fn a_finger_that_brings_the_focus_back_brings_no_hint() {
    let bin = row().key("bin").size(40, 40).on_press(Msg::Picked("bin")).hint("Deletes");
    let other = row().key("other").size(40, 40).on_press(Msg::Picked("other"));
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), row().child(bin).child(other));
    ui.set_hints(Some(guipui::paint::display::Hints::default()));
    let (pointer, position, kind) =
        (guipui::event::PointerId(1), Point::new(60.0, 20.0), guipui::event::PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position, kind });
    ui.handle(Event::PointerUp { pointer, position });
    ui.focus_key("bin");
    ui.run(1.0);
    assert_eq!(hint_shown(&mut ui), None);
    ui.handle(Event::Key(guipui::event::Key::Tab));
    ui.focus_key("bin");
    ui.run(1.0);
    assert!(hint_shown(&mut ui).is_some(), "a key does");
}

#[test]
fn a_hint_is_gone_once_what_it_is_about_is_pressed() {
    let menu = column().float(Float::below()).child(row().key("item").size(40, 40).on_press(Msg::Picked("item")));
    let more = row().key("more").size(40, 40).on_press(Msg::Picked("more")).hint("Deletes").child(menu);
    let mut ui: Ui<Msg> = Ui::new(Size::new(400.0, 300.0), column().size(400, 300).child(more));
    ui.set_hints(Some(guipui::paint::display::Hints::default()));
    ui.click_key("more");
    ui.run(1.0);
    assert_eq!(hint_shown(&mut ui), None, "it was pressed");
    let (pointer, position, kind) =
        (guipui::event::PointerId(1), Point::new(20.0, 20.0), guipui::event::PointerKind::Touch);
    ui.handle(Event::PointerDown { pointer, position, kind });
    ui.handle(Event::PointerUp { pointer, position });
    ui.run(1.0);
    assert_eq!(hint_shown(&mut ui), None, "so it was, with a finger");
    ui.focus_key("item");
    ui.run(1.0);
    assert_eq!(hint_shown(&mut ui), None, "it's not about what's in the menu");
}
