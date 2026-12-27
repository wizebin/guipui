mod bars;
mod canvas;
mod color;
mod dialogs;
mod icons;
mod layers;
pub mod menus;
mod panel;
mod parts;

use guipui::element::{Element, column, row};
use guipui::event::{Direction, Key, Shortcut};
use guipui::style::Length;
use guipui_widgets::controls::divider;
use guipui_widgets::theme::Theme;

use crate::app::assistant::commands;
use crate::app::{App, Msg};

const COMPACT: Theme = Theme { text_size: 13.0, control: 28.0, radius: 5.0, ..Theme::DARK };

pub fn theme_of(app: &App) -> Theme {
    let Theme { text_size, control, radius, .. } = COMPACT;
    if app.dark { COMPACT } else { Theme { text_size, control, radius, ..Theme::LIGHT } }
}

fn upright_line(theme: &Theme) -> Element<Msg> {
    column().width(1).height(Length::Fill(1.0)).background(theme.line)
}

pub fn view(app: &App) -> Element<Msg> {
    let theme = theme_of(app);
    let working = row()
        .width(Length::Fill(1.0))
        .expand(1)
        .child(bars::tools(&theme, app))
        .child(upright_line(&theme))
        .child(canvas::canvas(&theme, app))
        .child(upright_line(&theme))
        .child(panel::side(&theme, app));
    let mut root = column()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .provide(theme)
        .background(theme.surface)
        .child(bars::top(&theme, app))
        .child(divider(&theme))
        .child(working)
        .child(divider(&theme))
        .child(bars::status(&theme, app))
        .child(menus::context(&theme, app))
        .child(dialogs::dialogs(&theme, app))
        .on_text(|letters| Msg::Letters(letters.to_owned()))
        .on_key(|key| matches!(key, Key::Backspace | Key::Delete).then_some(Msg::Backspace))
        .focusable(false);
    let far = [
        (Key::Up, Direction::Up),
        (Key::Down, Direction::Down),
        (Key::Left, Direction::Left),
        (Key::Right, Direction::Right),
    ];
    for (key, direction) in far {
        root = root.shortcut(Shortcut::new(key).shift(), Msg::Nudge(direction, true));
    }
    commands(app).into_iter().chain(menus::offered(app)).fold(root, Element::command)
}
