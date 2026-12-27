use std::panic::{AssertUnwindSafe, catch_unwind};

use guipui::access::Role;
use guipui::element::{Element, column, input, stack, text};
use guipui::event::Key;
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::display::DrawCommand;
use guipui::ui::Ui;
use guipui_widgets::controls::{Tone, button, slider, tabs};
use guipui_widgets::dialog::dialog;
use guipui_widgets::theme::Theme;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Typed(String),
    Loud(f32),
    Tab(usize),
    Saved,
    Closed,
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

#[test]
fn text_takes_the_colour_around_it() {
    let (red, blue) = (Color::srgb(1.0, 0.0, 0.0), Color::srgb(0.0, 0.0, 1.0));
    let inner = column().child(text("red")).child(text("blue").color(blue));
    let mut ui = ui(column().child(text("white")).child(column().color(red).child(inner)));
    let drawn = ui.display_list();
    let colours: Vec<Color> = drawn
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { color, .. } => Some(*color),
            _ => None,
        })
        .collect();
    assert_eq!(colours, [Color::WHITE, red, blue]);
}

#[test]
fn what_changes_is_told_to_a_closure() {
    let theme = Theme::DARK;
    let page = column()
        .child(input("").key("field").on_input(Msg::Typed))
        .child(slider(&theme, 0.5, Msg::Loud).key("loud"))
        .child(tabs(&theme, &["One", "Two"], 0, Msg::Tab));
    let mut ui = ui(page);
    ui.focus_key("field");
    assert_eq!(ui.type_text("a").messages, [Msg::Typed("a".to_owned())]);
    assert!(matches!(ui.click_key("loud").messages[..], [Msg::Loud(_), ..]));
    assert_eq!(ui.activate_role(Role::Tab, "Two").messages, [Msg::Tab(1)]);
}

fn asking() -> Element<Msg> {
    let theme = Theme::DARK;
    let page = column().child(button(&theme, "Save", Tone::Plain).on_press(Msg::Saved));
    let body = button(&theme, "OK", Tone::Primary).on_press(Msg::Closed);
    stack().fill().child(page).child(dialog(&theme, "Sure?", body, Msg::Closed))
}

#[test]
fn a_test_can_press_no_more_than_a_person_could() {
    let behind = catch_unwind(AssertUnwindSafe(|| ui(asking()).activate_role(Role::Button, "Save")));
    assert!(behind.is_err(), "the dialog is in front of it");
    let two = column().children(["a", "b"].map(|key| text("Save").key(key).on_press(Msg::Saved)));
    let either = catch_unwind(AssertUnwindSafe(|| ui(two).activate_role(Role::Button, "Save")));
    assert!(either.is_err(), "it could be either");
}

#[test]
fn escape_closes_a_dialog() {
    assert_eq!(ui(asking()).press(Key::Escape).messages, [Msg::Closed]);
}
