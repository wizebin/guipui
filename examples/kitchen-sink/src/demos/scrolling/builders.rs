use guipui::component::Cx;
use guipui::element::{Element, column, hscroll, scroll, text};
use guipui::style::{Align, Justify};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let line = |line: usize| text(format!("Line {line} of thirty")).font_size(theme.text_size).color(theme.text);
    let card = |card: usize| {
        column()
            .key(format!("card-{card}"))
            .label(format!("Card {card}"))
            .size(110, 80)
            .shrink(0)
            .radius(8)
            .background(theme.accent.mix(theme.surface, card as f32 / 14.0))
            .justify(Justify::Center)
            .align(Align::Center)
            .focusable(true)
            .focused(|paint| theme.focused(paint))
            .child(text(card.to_string()).color(theme.text))
    };
    let boxed = theme.boxed(theme.background, theme.line);
    column()
        .gap(16)
        .child(scroll().key("down").height(150).pad(12).gap(6).paint(boxed).children((1..=30).map(line)))
        .child(hscroll().key("across").pad(12).gap(10).paint(boxed).children((1..=12).map(card)))
}
