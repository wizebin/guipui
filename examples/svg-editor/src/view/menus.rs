use guipui::access::Role;
use guipui::command::{Command as Offer, CommandInfo};
use guipui::element::{Element, column, row, spacer, text};
use guipui::geometry::Point;
use guipui::menu::Menu;
use guipui::paint::{Color, Paint};
use guipui::platform::Cursor;
use guipui::style::{Align, Float};
use guipui_widgets::controls::divider;
use guipui_widgets::menu::popup;
use guipui_widgets::theme::Theme;

use crate::app::commands::Command;
use crate::app::{App, Msg, Popup, Tool};
use crate::operate::arrange::Side;
use crate::platform::BROWSER;

type Sections = Vec<Vec<Command>>;

/// A page can't close itself, and all it can do to save is download.
fn is_offered(command: &Command) -> bool {
    !BROWSER || !matches!(command, Command::Close | Command::SaveAs)
}

fn sections() -> Vec<(&'static str, Sections)> {
    let mut sections = all_sections();
    for (_, sections) in &mut sections {
        sections.iter_mut().for_each(|section| section.retain(is_offered));
        sections.retain(|section| !section.is_empty());
    }
    sections.into()
}

fn all_sections() -> [(&'static str, Sections); 4] {
    let sides = [Side::Left, Side::Center, Side::Right, Side::Top, Side::Middle, Side::Bottom];
    [
        (
            "File",
            vec![
                vec![Command::New, Command::Open, Command::Import],
                vec![Command::Save, Command::SaveAs, Command::SaveSelection],
                vec![Command::PageSize, Command::Shortcuts],
                vec![Command::Close],
            ],
        ),
        (
            "Edit",
            vec![
                vec![Command::Undo, Command::Redo],
                vec![Command::Cut, Command::Copy, Command::Paste, Command::Duplicate, Command::Delete],
                vec![Command::SelectAll, Command::SelectNone],
            ],
        ),
        (
            "Object",
            vec![
                vec![Command::Group, Command::Ungroup],
                vec![Command::Mask, Command::Clip, Command::ReleaseMask],
                vec![Command::ToFront, Command::Forward, Command::Backward, Command::ToBack],
                sides.map(Command::Align).to_vec(),
                vec![Command::FlipAcross, Command::FlipDown, Command::ConvertToPath],
                vec![Command::Hide, Command::ShowAll],
            ],
        ),
        (
            "View",
            vec![
                vec![Command::ZoomIn, Command::ZoomOut, Command::ZoomActual, Command::ZoomPage, Command::ZoomSelection],
                vec![Command::Grid, Command::Snapping, Command::Theme],
            ],
        ),
    ]
}

pub fn menus() -> Vec<Menu> {
    let filled = |(title, sections): (&str, Sections)| {
        sections.into_iter().enumerate().fold(Menu::new(title), |menu, (place, section)| {
            let menu = if place > 0 { menu.separator() } else { menu };
            menu.commands(section.into_iter().map(Command::name))
        })
    };
    sections().into_iter().map(filled).collect()
}

pub fn offered(app: &App) -> Vec<Offer<Msg>> {
    let listed = sections().into_iter().flat_map(|(_, sections)| sections).flatten();
    listed.map(|command| offer(app, command)).collect()
}

pub fn changeable(app: &App) -> Vec<CommandInfo> {
    let listed = sections().into_iter().flat_map(|(_, sections)| sections).flatten();
    listed.map(|command| offer(app, command).title(command.label()).info()).collect()
}

fn offer(app: &App, command: Command) -> Offer<Msg> {
    let offer = Offer::simple(command.name(), "", Msg::Do(command))
        .title(label(app, command))
        .only_if(app.can(command), "there's nothing to use it on")
        .private();
    let offer = match command {
        Command::Grid => offer.checked(app.grid),
        Command::Snapping => offer.checked(app.snapping),
        Command::Theme => offer.checked(app.dark),
        _ => offer,
    };
    let offer = command.shortcut().into_iter().fold(offer, Offer::shortcut);
    command.also().into_iter().fold(offer, Offer::also)
}

pub fn chord_label(app: &App, command: Command) -> Option<String> {
    app.keymap.over(&command.name(), command.shortcut()).map(|shortcut| shortcut.to_string())
}

fn label(app: &App, command: Command) -> String {
    match command {
        Command::Undo => app.editor.undo_label().map_or("Undo".to_owned(), |step| format!("Undo {step}")),
        Command::Redo => app.editor.redo_label().map_or("Redo".to_owned(), |step| format!("Redo {step}")),
        other => other.label().to_owned(),
    }
}

fn line(theme: &Theme, app: &App, command: Command) -> Element<Msg> {
    let theme = *theme;
    let can = app.can(command);
    let ink = if command == Command::Delete { theme.danger } else { theme.text };
    let lit = theme.accent.with_alpha(0.25);
    let line = row()
        .key(format!("command-{command:?}"))
        .height(theme.control - 4.0)
        .pad_xy(10, 0)
        .gap(24)
        .radius(theme.radius - 1.0)
        .align(Align::Center)
        .role(Role::MenuItem)
        .label(label(app, command))
        .child(text(label(app, command)).font_size(theme.text_size).color(ink))
        .child(spacer())
        .child(chord_label(app, command).map(|chord| text(chord).font_size(theme.text_size - 1.0).color(theme.muted)));
    if !can {
        return line.disabled(true);
    }
    line.hovered(|paint| Paint { background: Some(lit), ..paint })
        .focused(|paint| Paint { background: Some(lit), ..paint })
        .cursor(Cursor::Pointer)
        .on_press(Msg::Do(command))
}

fn command_menu(theme: &Theme, app: &App, sections: Sections, float: Float) -> Element<Msg> {
    let depth = if app.dark { 0.5 } else { 0.18 };
    let mut menu = column()
        .key("menu")
        .pad(4)
        .min_width(200)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(Color::BLACK.with_alpha(depth), Point::new(0.0, 8.0), 20.0)
        .role(Role::Menu);
    for (place, section) in sections.into_iter().filter(|section| !section.is_empty()).enumerate() {
        if place > 0 {
            menu = menu.child(column().pad_xy(0, 4).child(divider(theme)));
        }
        menu = menu.children(section.into_iter().map(|command| line(theme, app, command)));
    }
    popup(menu, float, Msg::CloseMenu)
}

pub fn context(theme: &Theme, app: &App) -> Option<Element<Msg>> {
    let Some(Popup::Context(at)) = app.popup else { return None };
    let commands = app.context_commands();
    let mut sections: Sections = vec![Vec::new()];
    for command in commands {
        let begins = matches!(
            command,
            Command::Group | Command::ToFront | Command::ConvertToPath | Command::SelectAll | Command::ZoomPage
        );
        if begins || command == Command::Mask && app.tool == Tool::Select {
            sections.push(Vec::new());
        }
        if let Some(last) = sections.last_mut() {
            last.push(command);
        }
    }
    Some(command_menu(theme, app, sections, Float::at(at)))
}
