use guipui::component::Cx;
use guipui::element::{Element, column, row, stack, text, tiles, wrap};
use guipui::paint::Color;
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;

fn block(label: &str, face: Color, ink: Color) -> Element<Msg> {
    row()
        .pad_xy(12, 8)
        .radius(6)
        .background(face)
        .justify(Justify::Center)
        .align(Align::Center)
        .child(text(label).font_size(13).color(ink))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let part = |label: &str| block(label, theme.accent.with_alpha(0.2), theme.text);
    let cards = ["One", "Two", "Three", "Four", "Five"].map(|label| part(label).height(44));
    let words = ["Wraps", "onto", "another", "line", "once", "there", "is", "no", "more", "room"];
    let sizes = row()
        .gap(8)
        .child(part("Fits its words"))
        .child(part("Takes the rest").expand(1))
        .child(part("90 wide").width(90));
    let layers = stack()
        .height(70)
        .child(column().size(Length::Fill(1.0), Length::Fill(1.0)).radius(6).background(theme.line))
        .child(part("A stack lays its children over each other").center_self())
        .child(part("Corner").align_x(Align::End).align_y(Align::Start));
    column()
        .gap(16)
        .child(sizes)
        .child(row().gap(8).child(part("One share").expand(1)).child(part("Two shares").expand(2)))
        .child(row().gap(8).justify(Justify::SpaceBetween).child(part("Pushed")).child(part("Apart")))
        .child(wrap().gap(8).children(words.map(part)))
        .child(tiles(120).gap(8).children(cards))
        .child(layers)
}
