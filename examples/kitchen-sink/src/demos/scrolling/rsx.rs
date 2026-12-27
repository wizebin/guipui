use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::{Align, Justify};
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let lines = (1..=30).map(|line| {
        rsx! { <text font_size={theme.text_size} color={theme.text}>"Line "{line}" of thirty"</text> }
    });
    let cards = (1..=12).map(|card| {
        let fade = card as f32 / 14.0;
        rsx! {
            <column
                key={format!("card-{card}")}
                label={format!("Card {card}")}
                size={(110, 80)}
                shrink=0
                radius=8
                background={theme.accent.mix(theme.surface, fade)}
                justify={Justify::Center}
                align={Align::Center}
                focusable
                focused={|paint| theme.focused(paint)}
            >
                <text color={theme.text}>{card}</text>
            </column>
        }
    });
    rsx! {
        <column gap=16>
            <scroll key="down" height=150 pad=12 gap=6 paint={theme.boxed(theme.background, theme.line)}>
                {lines.collect::<Vec<Element<Msg>>>()}
            </scroll>
            <hscroll key="across" pad=12 gap=10 paint={theme.boxed(theme.background, theme.line)}>
                {cards.collect::<Vec<Element<Msg>>>()}
            </hscroll>
        </column>
    }
}
