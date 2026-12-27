mod bar;
mod glyphs;
mod overlay;
#[cfg(any(target_arch = "wasm32", test))]
pub mod page;
mod panel;
mod parts;

use guipui::element::{Element, column};
use guipui::style::Length;
use guipui::ui::Ui;
use guipui_widgets::theme::Theme;

use crate::app::{App, Msg, Stage};
use crate::view::bar::{countdown, recording};
use crate::view::overlay::{choose_window, select_area};
use crate::view::panel::panel;

pub fn theme_of(app: &App) -> Theme {
    if app.settings.light { Theme::LIGHT } else { Theme::DARK }
}

pub fn view(app: &App) -> Element<Msg> {
    let theme = theme_of(app);
    let shown = match &app.stage {
        Stage::Hidden | Stage::Picking | Stage::Working | Stage::Select { .. } | Stage::Windows { .. } => None,
        Stage::Panel => Some(panel(app, &theme)),
        Stage::Countdown { left, job } => Some(countdown(&theme, *left, app.settings.delay, job)),
        Stage::Recording { plan, elapsed, .. } => Some(recording(&theme, plan, *elapsed)),
    };
    column().size(Length::Fill(1.0), Length::Fill(1.0)).provide(theme).child(shown)
}

/// What had the focus goes as an area is drawn, and Enter should then take it.
pub fn focus_confirm(ui: &mut Ui<Msg>) {
    if ui.focused_key().is_none() {
        ui.focus_key("confirm");
    }
}

pub fn overlay(app: &App, display: usize) -> Element<Msg> {
    let theme = theme_of(app);
    let shown = match &app.stage {
        Stage::Select { display: chosen, selection } => Some(select_area(app, &theme, display, *chosen, selection)),
        Stage::Windows { lit, .. } => Some(choose_window(app, &theme, display, *lit)),
        _ => None,
    };
    column().size(Length::Fill(1.0), Length::Fill(1.0)).provide(theme).child(shown)
}
