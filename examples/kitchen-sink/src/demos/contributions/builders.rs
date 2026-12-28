use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::{Element, column, row, text};
use guipui::paint::Color;
use guipui::style::{Align, Float};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::dates::Date;
use guipui_widgets::menu::{MenuItem, menu, popup};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::contributions::{ContributionLook, ContributionsProps, contributions, made_up_days};
use guipui_widgets::icons::{Icon, icon};

const LAST: Date = Date::new(2024, 12, 20).unwrap();

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let days = cx.memo("days", (), || Arc::new(made_up_days(LAST, 369, 2024)));
    let total: u32 = days.iter().map(|day| day.count).sum();
    let open = cx.state("open", || false);
    let accented = cx.state("accented", || false);
    let plain = if theme.is_dark() { ContributionLook::DARK } else { ContributionLook::LIGHT };
    let step = |amount: f32| -> Color { plain.levels[0].mix(theme.accent, amount) };
    let look = match accented.get() {
        true => ContributionLook { levels: [plain.levels[0], step(0.3), step(0.5), step(0.75), step(1.0)], ..plain },
        false => plain,
    };
    let choices = vec![
        MenuItem::new("Green squares", (accented.set(false), open.set(false))).key("green"),
        MenuItem::new("The theme's accent", (accented.set(true), open.set(false))).key("accent"),
    ];
    let choices = popup(menu(&theme, choices), Float::below().align(Align::End).gap(4), open.set(false));
    let title = format!("{},{:03} contributions in the last year", total / 1000, total % 1000);
    let settings = button(&theme, "Contribution settings", Tone::Quiet)
        .key("settings")
        .on_press(open.toggle())
        .expanded(*open.get())
        .child(icon(Icon::Down, 12.0, theme.muted))
        .child(open.get().then_some(choices));
    column()
        .gap(10)
        .child(row().align(Align::Center).child(text(title).expand(1).color(theme.text)).child(settings))
        .child(contributions(ContributionsProps {
            name: "year",
            days,
            look,
            note: "Every number here is made up".to_owned(),
            ..ContributionsProps::default()
        }))
}
