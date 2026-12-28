use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::theme::{Tint, theme};

use crate::app::Msg;
use guipui_widgets::badge::{avatar, avatar_group, avatar_with_status};

const PEOPLE: [&str; 6] = ["Fern Hollow", "Moss Banks", "Reed Waters", "Ivy Wall", "Sage Hill", "Clover Field"];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    rsx! {
        <column gap=18>
            <row gap=12 align={Align::Center}>
                {avatar(PEOPLE[0], 28.0)}
                {avatar(PEOPLE[1], 40.0)}
                {avatar(PEOPLE[2], 56.0)}
            </row>
            <row gap=12 align={Align::Center}>
                {avatar_with_status(&theme, PEOPLE[3], 44.0, Tint::Good, "here now")}
                {avatar_with_status(&theme, PEOPLE[4], 44.0, Tint::Warning, "away")}
                {avatar_with_status(&theme, PEOPLE[5], 44.0, Tint::Neutral, "offline")}
            </row>
            {avatar_group(&theme, &PEOPLE, 36.0, 4)}
        </column>
    }
}
