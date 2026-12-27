use guipui::component::Cx;
use guipui::element::Element;
use guipui::paint::Color;
use guipui::style::{Align, Justify, Length};
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{field, switch};
use guipui_widgets::theme::theme;

use crate::app::{Behind, Msg};
use crate::kit::backdrop::{Flow, Palette, backdrop};
use crate::kit::choice::segmented;

const NAMES: [&str; 3] = ["Dusk", "Sea", "Meadow"];
const PALETTES: [Palette; 3] = [Palette::DUSK, Palette::SEA, Palette::MEADOW];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let behind = cx.context::<Behind>().is_some_and(|behind| behind.0);
    let flow = cx.state("flow", Flow::default).get().clone();
    let chosen = cx.state("chosen", || 0);
    let words = cx.state("words", String::new);
    let (write, typed) = (words.setter(), flow.clone());
    let typing = field(&theme, words.get()).key("words").label("Words").placeholder("Type something").width(230);
    let typing = typing.on_change(move |text| {
        typed.tap();
        write.set(text.to_owned())
    });
    let everywhere = switch(&theme, behind, "Behind the whole window");
    rsx! {
        <column gap=16>
            <stack height=320 clip>
                {backdrop(&flow, PALETTES[*chosen.get()])}
                <column size=(Length::Fill(1.0), Length::Fill(1.0)) align={Align::Center} justify={Justify::Center}
                    gap=14>
                    <text font_size=24 weight=600 color={Color::WHITE}>"Move, press and type"</text>
                    {typing}
                </column>
            </stack>
            <row>{segmented(&theme, "palette", &NAMES, *chosen.get(), chosen.setter().into())}</row>
            {everywhere.key("behind").on_press(Msg::Behind(!behind))}
        </column>
    }
}
