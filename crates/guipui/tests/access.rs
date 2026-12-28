use guipui::access::{AccessAction, AccessNode, Live, Refusal, Role};
use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, list, row, scroll, text};
use guipui::event::{Direction, Event, Key, Modifiers, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::style::Float;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pressed(usize),
    Typed(String),
    Sent,
    Set(i32),
    Turned,
    Opened,
    Closed,
    Steered(Direction),
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

fn button(key: &str) -> Element<Msg> {
    row().key(key).size(80, 30).on_press(Msg::Pressed(1)).child(text(key))
}

fn node(ui: &mut Ui<Msg>, key: &str) -> AccessNode {
    let tree = ui.access_tree();
    tree.into_iter().find(|node| node.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("nothing keyed {key}"))
}

fn act(ui: &mut Ui<Msg>, key: &str, action: AccessAction) -> Result<Vec<Msg>, Refusal> {
    let id = ui.find(key).unwrap_or_else(|| panic!("nothing keyed {key}")).id;
    ui.perform(id, &action).map(|response| response.messages)
}

#[test]
fn pressing_focuses_and_answers_with_what_the_press_raises() {
    let mut ui = ui(column().child(button("go")));
    assert_eq!(act(&mut ui, "go", AccessAction::Activate), Ok(vec![Msg::Pressed(1)]));
    let id = ui.find("go").map(|node| node.id);
    assert_eq!(ui.focused(), id);
    assert_eq!(act(&mut ui, "go", AccessAction::OpenMenu), Err(Refusal::Unsupported));
}

#[test]
fn a_disabled_element_and_whatever_is_in_it_cannot_be_used_by_anyone() {
    let root = column().key("form").disabled(true).child(button("go")).child(input("old").key("name").size(80, 20));
    let mut ui = ui(root);
    assert_eq!(act(&mut ui, "go", AccessAction::Activate), Err(Refusal::Disabled));
    assert!(ui.click_key("go").messages.is_empty());
    ui.focus_key("go");
    assert_eq!(ui.focused(), None);
    assert!(ui.press(Key::Tab).messages.is_empty());
    assert_eq!(ui.focused(), None);
    assert!(node(&mut ui, "go").disabled);
}

#[test]
fn what_a_person_cannot_see_is_refused() {
    let hidden = column().decorative().child(button("ghost"));
    let clipped = column().size(100, 0).clip().child(button("folded"));
    let mut ui = ui(column().child(hidden).child(clipped));
    assert_eq!(act(&mut ui, "ghost", AccessAction::Activate), Err(Refusal::Hidden));
    assert_eq!(act(&mut ui, "folded", AccessAction::Activate), Err(Refusal::Hidden));
    let gone = ui.find("ghost").map(|node| node.id.keyed("no")).unwrap();
    assert_eq!(ui.perform(gone, &AccessAction::Activate), Err(Refusal::Gone));
}

#[test]
fn nothing_behind_a_modal_can_be_used_until_it_goes() {
    let sheet = column().key("sheet").float(Float::screen()).focus_scope().on_dismiss(Msg::Closed).child(button("ok"));
    let mut ui = ui(column().child(button("go")).child(sheet));
    assert!(node(&mut ui, "go").blocked);
    assert!(!node(&mut ui, "ok").blocked);
    assert_eq!(act(&mut ui, "go", AccessAction::Activate), Err(Refusal::Blocked));
    assert_eq!(act(&mut ui, "ok", AccessAction::Activate), Ok(vec![Msg::Pressed(1)]));
    assert_eq!(act(&mut ui, "ok", AccessAction::Dismiss), Ok(vec![Msg::Closed]));
}

#[test]
fn something_that_takes_no_focus_is_refused_when_it_is_covered() {
    let target = column().key("under").size(80, 30).on_press(Msg::Pressed(2)).focusable(false);
    let cover = column().absolute().size(400, 300).blocks_pointer(true);
    let mut covered = ui(column().size(400, 300).child(target.clone()).child(cover));
    assert_eq!(act(&mut covered, "under", AccessAction::Activate), Err(Refusal::Blocked));
    let mut bare = ui(column().size(400, 300).child(target));
    assert_eq!(act(&mut bare, "under", AccessAction::Activate), Ok(vec![Msg::Pressed(2)]));
}

#[test]
fn text_is_set_whole_or_typed_over_the_selection() {
    let field = |value: &str| {
        let field = input(value).key("name").size(200, 20);
        field.on_change(|text: &str| Msg::Typed(text.to_owned())).on_submit(Msg::Sent)
    };
    let mut ui = ui(column().child(field("hello world")).child(input("fixed").key("fixed").size(90, 20)));
    let typed = |text: &str| Ok(vec![Msg::Typed(text.to_owned())]);
    assert_eq!(act(&mut ui, "name", AccessAction::SetText("two\nlines".to_owned())), typed("two lines"));
    assert_eq!(act(&mut ui, "name", AccessAction::Select { anchor: 0, caret: 5 }), Ok(vec![]));
    assert_eq!(act(&mut ui, "name", AccessAction::ReplaceSelection("bye".to_owned())), typed("bye world"));
    assert_eq!(act(&mut ui, "name", AccessAction::Submit), Ok(vec![Msg::Sent]));
    assert_eq!(act(&mut ui, "fixed", AccessAction::SetText("no".to_owned())), Err(Refusal::Unsupported));
}

#[test]
fn a_password_says_nothing_of_itself() {
    let field = input("hunter2").key("secret").password().size(200, 20);
    let mut ui = ui(column().child(field.on_change(|text: &str| Msg::Typed(text.to_owned()))));
    let secret = node(&mut ui, "secret");
    assert_eq!((secret.masked, secret.text), (true, None));
    let layout = ui.text_layout(secret.id).unwrap();
    assert_eq!(layout.text.chars().count(), 7);
    assert!(!layout.text.contains("hunter"));
}

#[test]
fn values_stay_in_range_and_step() {
    let dial = |value: f32| {
        let dial = column().key("dial").size(100, 20).focusable(true).value(value).range(0, 100, 5);
        column().child(dial.role(Role::SpinButton).on_set_value(|value| Msg::Set(value as i32)))
    };
    let mut ui = ui(dial(98.0));
    assert_eq!(act(&mut ui, "dial", AccessAction::SetValue(40.0)), Ok(vec![Msg::Set(40)]));
    assert_eq!(act(&mut ui, "dial", AccessAction::Increment), Ok(vec![Msg::Set(100)]));
    assert_eq!(act(&mut ui, "dial", AccessAction::Decrement), Ok(vec![Msg::Set(93)]));
    for wrong in [101.0, f32::NAN, f32::INFINITY] {
        assert_eq!(act(&mut ui, "dial", AccessAction::SetValue(wrong)), Err(Refusal::BadValue));
    }
}

#[test]
fn folding_does_nothing_when_it_is_so_already() {
    let shut = button("fold").expanded(false);
    let line = button("line").expanded(true).on_nav(|direction| Some(Msg::Steered(direction)));
    let mut ui = ui(column().child(shut).child(line));
    assert_eq!(act(&mut ui, "fold", AccessAction::Collapse), Ok(vec![]));
    assert_eq!(act(&mut ui, "fold", AccessAction::Expand), Ok(vec![Msg::Pressed(1)]));
    assert_eq!(act(&mut ui, "line", AccessAction::Collapse), Ok(vec![Msg::Steered(Direction::Left)]));
}

#[test]
fn custom_actions_are_listed_and_done_by_name() {
    let wheel = column().key("wheel").size(50, 50).label("Wheel").on_context(|_| Msg::Opened);
    let mut ui = ui(column().child(wheel.action("rotate", "Turns it a quarter", Msg::Turned)));
    let wheel = node(&mut ui, "wheel");
    assert_eq!((&*wheel.actions[0].name, &*wheel.actions[0].description), ("rotate", "Turns it a quarter"));
    assert_eq!((wheel.role, wheel.has_menu), (Role::Group, true));
    assert_eq!(act(&mut ui, "wheel", AccessAction::Named("rotate".to_owned())), Ok(vec![Msg::Turned]));
    assert_eq!(act(&mut ui, "wheel", AccessAction::Named("explode".to_owned())), Err(Refusal::Unsupported));
    assert_eq!(act(&mut ui, "wheel", AccessAction::OpenMenu), Ok(vec![Msg::Opened]));
}

#[test]
fn a_long_list_says_how_many_rows_it_has_and_can_be_brought_to_one() {
    let line = |index: usize| button(&format!("row-{index}"));
    let mut ui = ui(column().size(400, 300).child(list(10_000, 30, line).key("list").expand(1)));
    let whole = node(&mut ui, "list");
    assert_eq!((whole.role, whole.extent), (Role::List, Some((10_000, 1))));
    let first = ui.access_tree().into_iter().find(|node| node.cell == Some((1, 0))).unwrap();
    assert_eq!((first.role, first.position), (Role::Button, Some((2, 10_000))));
    assert_eq!(act(&mut ui, "list", AccessAction::ShowRow(7_000)), Ok(vec![]));
    assert_eq!(act(&mut ui, "row-7000", AccessAction::Activate), Ok(vec![Msg::Pressed(1)]));
    assert_eq!(act(&mut ui, "list", AccessAction::ShowRow(10_000)), Err(Refusal::BadValue));
}

#[test]
fn acting_on_something_out_of_view_scrolls_to_it() {
    let lines = (0..50).map(|index| button(&format!("line-{index}")));
    let mut ui = ui(column().size(400, 300).child(scroll().key("all").expand(1).children(lines)));
    assert_eq!(act(&mut ui, "line-40", AccessAction::Activate), Ok(vec![Msg::Pressed(1)]));
    assert!(ui.scroll_offset("all") > 500.0);
    assert_eq!(act(&mut ui, "all", AccessAction::ScrollTo(Point::ZERO)), Ok(vec![]));
    assert_eq!(ui.scroll_offset("all"), 0.0);
    assert_eq!(act(&mut ui, "line-0", AccessAction::ScrollBy(Point::new(0.0, 90.0))), Ok(vec![]));
    assert_eq!(ui.scroll_offset("all"), 90.0);
}

fn counter(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let count = cx.state("count", || 0);
    row().key("inner").size(80, 30).on_press(count.update(|count| *count += 1)).child(text(count.get().to_string()))
}

#[test]
fn what_is_said_of_a_component_holds_as_it_changes_by_itself() {
    let mut ui = ui(column().child(component(counter, ()).label("Count").live(Live::Polite)));
    ui.click_key("inner");
    let counted = node(&mut ui, "inner");
    assert_eq!((counted.name.as_str(), counted.live), ("Count", Live::Polite));
    assert_eq!(ui.visible_texts(), ["1"]);
    ui.set_root(column().child(component(counter, ()).label("Tally")));
    assert_eq!(node(&mut ui, "inner").name, "Tally");
}

#[test]
fn a_redacted_picture_shows_nothing_private_or_secret() {
    let ink = Color::hex(0xff_0000);
    let private = column().private().size(100, 40).background(Color::hex(0x00_ff00)).child(text("PIN 1234").color(ink));
    let secret = input("hunter2").key("secret").password().size(200, 30).color(ink);
    let root = column().child(private).child(secret).child(text("shown").color(Color::WHITE));
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    let mut ui: Ui<Msg> = Ui::new(Size::new(300.0, 200.0), root).with_measure(fonts);
    let (plain, covered) = (ui.picture(1.0, false).unwrap(), ui.picture(1.0, true).unwrap());
    let red = |data: &[u8]| data.as_chunks::<4>().0.iter().filter(|[red, green, ..]| *red > 60 && *green < 30).count();
    assert!(red(&plain.data) > 20);
    assert_eq!(red(&covered.data), 0);
    assert!(covered.data.as_chunks::<4>().0.iter().any(|[red, green, ..]| *red > 200 && *green > 200));
    assert!(covered.encode_png().unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn a_key_that_would_use_something_marked_needs_confirmation() {
    let save = Shortcut::new(Key::Character('s')).control();
    let risky = button("wipe").needs_confirmation().shortcut(save, Msg::Sent);
    let mut ui = ui(column().child(button("safe")).child(risky));
    ui.focus_key("safe");
    let enter = Shortcut { key: Key::Enter, modifiers: Modifiers::NONE };
    assert!(!ui.key_needs_confirmation(&enter));
    assert!(ui.key_needs_confirmation(&save));
    ui.focus_key("wipe");
    assert!(ui.key_needs_confirmation(&enter));
    assert!(!ui.key_needs_confirmation(&Shortcut { key: Key::Tab, ..enter }));
    assert_eq!(ui.handle(Event::Modifiers(Modifiers::NONE)).messages, []);
}

#[test]
fn space_presses_and_letters_are_shortcuts_unless_something_takes_text() {
    let find = Shortcut::new(Key::Character('f'));
    let help = Shortcut::new(Key::Character('?'));
    let wipe = button("wipe").needs_confirmation().shortcut(Shortcut::new(Key::Character('w')), Msg::Turned);
    let root = column()
        .shortcut(find, Msg::Opened)
        .shortcut(help, Msg::Closed)
        .on_text(|typed| Msg::Typed(typed.to_owned()))
        .child(button("save"))
        .child(button("off").disabled(true))
        .child(wipe)
        .child(input("").key("field").on_change(|typed| Msg::Typed(typed.to_owned())))
        .child(column().key("list").size(20, 20).focusable(true).on_text(|_| Msg::Sent));
    let mut ui = ui(root);
    let typed = |words: &str| vec![Msg::Typed(words.to_owned())];

    ui.focus_key("save");
    assert_eq!(ui.type_text(" ").messages, [Msg::Pressed(1)]);
    assert_eq!(ui.type_text("f").messages, [Msg::Opened]);
    assert_eq!(ui.type_text("F").messages, [Msg::Opened], "Caps Lock is on");
    assert_eq!(ui.type_text("fig").messages, typed("fig"));
    assert_eq!(ui.type_text("x").messages, typed("x"));
    ui.handle(Event::Modifiers(Modifiers { shift: true, ..Modifiers::NONE }));
    assert_eq!(ui.type_text("?").messages, [Msg::Closed]);
    assert_eq!(ui.type_text("F").messages, typed("F"), "with Shift it's another shortcut");
    ui.handle(Event::Modifiers(Modifiers::NONE));
    assert!(ui.text_needs_confirmation("w") && !ui.text_needs_confirmation("wide"));

    ui.focus_key("field");
    assert_eq!(ui.type_text("f").messages, typed("f"));
    assert_eq!(ui.type_text(" ").messages, typed(" "));
    assert!(!ui.text_needs_confirmation("w"), "it goes in the field");
    ui.focus_key("list");
    assert_eq!(ui.type_text("f").messages, [Msg::Sent], "what has the focus comes first");
    assert!(!ui.focus_key("off"), "it can't have the focus");
}

#[test]
fn a_button_is_not_called_by_what_floats_from_it() {
    let menu = column().float(Float::below()).child(row().child(text("Rename"))).child(text("Delete"));
    let mut ui = ui(column().child(button("More").child(menu).child(text("than ever"))));
    assert_eq!(node(&mut ui, "More").name, "More than ever");
}
