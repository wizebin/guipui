use guipui::component::Cx;
use guipui::element::{Element, column, row};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::badge::{avatar, avatar_group, avatar_with_status};
use crate::kit::look::Tint;

const PEOPLE: [&str; 6] = ["Fern Hollow", "Moss Banks", "Reed Waters", "Ivy Wall", "Sage Hill", "Clover Field"];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let line = || row().gap(12).align(Align::Center);
    column()
        .gap(18)
        .child(
            line()
                .child(avatar(&theme, PEOPLE[0], 28.0))
                .child(avatar(&theme, PEOPLE[1], 40.0))
                .child(avatar(&theme, PEOPLE[2], 56.0)),
        )
        .child(
            line()
                .child(avatar_with_status(&theme, PEOPLE[3], 44.0, Tint::Good, "here now"))
                .child(avatar_with_status(&theme, PEOPLE[4], 44.0, Tint::Warning, "away"))
                .child(avatar_with_status(&theme, PEOPLE[5], 44.0, Tint::Neutral, "offline")),
        )
        .child(avatar_group(&theme, &PEOPLE, 36.0, 4))
}
