use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::Element;
use guipui::paint::Color;
use guipui::style::{Align, Float};
use guipui_macros::{component, rsx};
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
    rsx! {
        <column gap=10>
            <row align={Align::Center}>
                <text expand=1 color={theme.text}>
                    {total / 1000}","{format!("{:03}", total % 1000)}" contributions in the last year"
                </text>
                {button(&theme, "Contribution settings", Tone::Quiet)
                    .key("settings")
                    .on_press(open.toggle())
                    .expanded(*open.get())
                    .child(icon(Icon::Down, 12.0, theme.muted))
                    .child(open.get().then_some(choices))}
            </row>
            <contributions name="year" days={days} look={look} note="Every number here is made up" />
        </column>
    }
}
