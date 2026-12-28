use guipui::access::Role;
use guipui::component::{Callback, Function};
use guipui::element::{Element, column};
use guipui::event::{Direction, Event, Key};
use guipui::geometry::Size;
use guipui::ui::Ui;
use guipui_widgets::date_picker::{DatePickerProps, date_picker};
use guipui_widgets::dates::Date;
use guipui_widgets::icons::Icon;
use guipui_widgets::menu::MenuItem;
use guipui_widgets::menu_button::{MenuButtonProps, menu_button};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Renamed,
    Deleted,
    Picked(Date),
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(500.0, 500.0), column().pad(20).child(root))
}

fn items() -> Function<(), Vec<MenuItem<Msg>>> {
    Function::new(|()| {
        vec![
            MenuItem::new("Rename", Msg::Renamed),
            MenuItem::Separator,
            MenuItem::new("Delete", Msg::Deleted).key("delete").danger(),
        ]
    })
}

#[test]
fn a_menu_button_opens_and_choosing_closes_it() {
    for icon in [None, Some(Icon::More)] {
        let mut ui = ui(menu_button(MenuButtonProps { icon, ..MenuButtonProps::new("more", "More", items()) }));
        assert_eq!(ui.by_role(Role::Button, "More").expanded, Some(false));
        ui.focus_key("more");
        ui.handle(Event::Activate);
        assert_eq!(ui.by_role(Role::Button, "More").expanded, Some(true));
        let delete = ui.rect("delete").center();
        assert_eq!(ui.click(delete).messages, [Msg::Deleted]);
        assert!(ui.find("more-menu").is_none());
        assert_eq!(ui.focused_key().as_deref(), Some("more"));
        ui.handle(Event::Activate);
        ui.handle(Event::Back);
        assert!(ui.find("more-menu").is_none());
    }
}

#[test]
fn a_day_is_picked_by_keys_and_not_past_the_limits() {
    let today = Date::new(2027, 3, 9).unwrap();
    let mut ui = ui(date_picker(DatePickerProps {
        earliest: Some(today),
        ..DatePickerProps::new("leave", "Leave", None, today, Callback::new(Msg::Picked))
    }));
    assert_eq!(ui.by_role(Role::Button, "Leave").value_text.as_deref(), Some("Nothing picked"));
    ui.focus_key("leave");
    ui.handle(Event::Activate);
    assert!(ui.visible_texts().iter().any(|text| text == "March 2027"));
    ui.nav(Direction::Left);
    ui.nav(Direction::Down);
    ui.handle(Event::Key(Key::PageDown));
    assert_eq!(ui.handle(Event::Activate).messages, [Msg::Picked(Date::new(2027, 4, 16).unwrap())]);
}

#[test]
fn a_picked_day_is_written_as_asked() {
    let day = Date::new(2027, 3, 9).unwrap();
    let props = || DatePickerProps::new("leave", "Leave", Some(day), day, Callback::new(Msg::Picked));
    assert!(ui(date_picker(props())).visible_texts().iter().any(|text| text == "9 Mar 2027"));
    let written = Function::new(|date: Date| format!("{}/{}", date.month(), date.day()));
    let mut ui = ui(date_picker(DatePickerProps { written: Some(written), ..props() }));
    assert!(ui.visible_texts().iter().any(|text| text == "3/9"));
    assert_eq!(ui.by_role(Role::Button, "Leave").value_text.as_deref(), Some("Tuesday, 9 March 2027"));
}
