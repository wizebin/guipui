use guipui::component::Cx;
use guipui::element::{Element, tiles};
use guipui::paint::Color;
use guipui::style::{Align, Justify, Length};
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;

fn block(label: &str, face: Color, ink: Color) -> Element<Msg> {
    rsx! {
        <row pad_xy=(12, 8) radius=6 background={face} justify={Justify::Center} align={Align::Center}>
            <text font_size=13 color={ink}>{label}</text>
        </row>
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let part = |label: &str| block(label, theme.accent.with_alpha(0.2), theme.text);
    let cards = ["One", "Two", "Three", "Four", "Five"].map(|label| part(label).height(44));
    rsx! {
        <column gap=16>
            <row gap=8>{part("Fits its words")}{part("Takes the rest").expand(1)}{part("90 wide").width(90)}</row>
            <row gap=8>{part("One share").expand(1)}{part("Two shares").expand(2)}</row>
            <row gap=8 justify={Justify::SpaceBetween}>{part("Pushed")}{part("Apart")}</row>
            <wrap gap=8>
                {["Wraps", "onto", "another", "line", "once", "there", "is", "no", "more", "room"].map(part).to_vec()}
            </wrap>
            {tiles(120).gap(8).children(cards)}
            <stack height=70>
                <column size={(Length::Fill(1.0), Length::Fill(1.0))} radius=6 background={theme.line} />
                {part("A stack lays its children over each other").align_x(Align::Center).align_y(Align::Center)}
                {part("Corner").align_x(Align::End).align_y(Align::Start)}
            </stack>
        </column>
    }
}
