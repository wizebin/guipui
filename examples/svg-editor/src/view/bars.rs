use guipui::access::Role;
use guipui::element::{Element, column, row, spacer, text};
use guipui::geometry::Axis;
use guipui::group::Group;
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_widgets::menu_bar::{MenuBarProps, menu_bar};
use guipui_widgets::theme::Theme;

use super::icons::{Icon, icon};
use super::menus::{chord_label, menus, offered};
use super::parts::{icon_button, small};
use crate::app::commands::Command;
use crate::app::{App, Msg, Tool};

fn drawn_menus(app: &App) -> Option<Element<Msg>> {
    let props = || MenuBarProps { menus: menus(), commands: offered(app), keymap: app.keymap.clone() };
    (!app.native_menus).then(|| menu_bar(props()))
}

fn command_button(theme: &Theme, app: &App, which: Icon, command: Command) -> Element<Msg> {
    let name = match chord_label(app, command) {
        Some(chord) => format!("{} ({chord})", command.label()),
        None => command.label().to_owned(),
    };
    icon_button(theme, which, &name, false, app.can(command).then_some(Msg::Do(command)))
        .key(format!("button-{command:?}"))
        .label(command.label())
}

pub fn top(theme: &Theme, app: &App) -> Element<Msg> {
    let zoom = format!("{}%", (app.camera.zoom * 100.0).round());
    row()
        .width(Length::Fill(1.0))
        .pad_xy(8, 6)
        .gap(2)
        .align(Align::Center)
        .child(drawn_menus(app))
        .child(spacer())
        .child(text(app.title()).font_size(theme.text_size).weight(600).color(theme.text).truncate_middle().shrink(1))
        .child(spacer())
        .child(command_button(theme, app, Icon::Undo, Command::Undo))
        .child(command_button(theme, app, Icon::Redo, Command::Redo))
        .child(column().width(10))
        .child(command_button(theme, app, Icon::Minus, Command::ZoomOut))
        .child(
            row()
                .key("zoom")
                .size(56, theme.control)
                .justify(Justify::Center)
                .align(Align::Center)
                .radius(theme.radius)
                .hovered(|paint| Paint { background: Some(theme.text.with_alpha(0.1)), ..paint })
                .focused(|paint| theme.focused(paint))
                .cursor(Cursor::Pointer)
                .on_press(Msg::Do(Command::ZoomPage))
                .role(Role::Button)
                .label(format!("Zoom {zoom}, fit page"))
                .hint("Fit page")
                .child(text(zoom).font_size(theme.text_size).color(theme.text)),
        )
        .child(command_button(theme, app, Icon::Plus, Command::ZoomIn))
}

pub fn tools(theme: &Theme, app: &App) -> Element<Msg> {
    let tool = |tool: Tool| {
        let name = format!("{} ({})", tool.name(), tool.letter().to_ascii_uppercase());
        let button = icon_button(theme, Icon::Tool(tool), &name, app.tool == tool, Some(Msg::PickTool(tool)));
        let button = button.key(format!("tool-{tool:?}")).label(tool.name()).selected(app.tool == tool);
        let gap = matches!(tool, Tool::Pan | Tool::Star).then(|| column().height(8));
        column().child(button).child(gap)
    };
    column()
        .pad_xy(7, 8)
        .gap(3)
        .role(Role::Group)
        .label("Tools")
        .group(Group::list(Axis::Vertical))
        .children(Tool::ALL.map(tool))
}

pub fn status(theme: &Theme, app: &App) -> Element<Msg> {
    let (words, ink) = match &app.notice {
        Some(notice) => (notice.words.clone(), if notice.bad { theme.danger } else { theme.text }),
        None => (app.tool.help().to_owned(), theme.muted),
    };
    let place = app.pointer.map(|pointer| {
        let place = app.page_point(pointer);
        format!("{}, {}", place.x.round(), place.y.round())
    });
    let connected = (!app.clients.is_empty()).then(|| format!("Connected: {}", app.clients.join(", ")));
    let close = app.notice.is_some().then(|| {
        row()
            .key("dismiss")
            .size(18, 18)
            .justify(Justify::Center)
            .align(Align::Center)
            .radius(4)
            .hovered(|paint| Paint { background: Some(theme.text.with_alpha(0.1)), ..paint })
            .focused(|paint| theme.focused(paint))
            .cursor(Cursor::Pointer)
            .on_press(Msg::Dismiss)
            .label("Dismiss")
            .child(icon(Icon::Cross, 10.0, theme.muted))
    });
    row()
        .width(Length::Fill(1.0))
        .height(26)
        .pad_xy(12, 0)
        .gap(8)
        .align(Align::Center)
        .child(small(theme, words, ink).truncate().shrink(1).key("status"))
        .child(close)
        .child(spacer())
        .child(connected.map(|names| small(theme, names, theme.accent).key("clients")))
        .child(place.map(|place| small(theme, place, theme.muted)))
}
