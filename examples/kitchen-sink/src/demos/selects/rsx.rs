use std::sync::Arc;

use guipui::component::{Callback, Cx};
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::select::{SelectProps, select};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const PLANETS: [&str; 5] = ["Mercury", "Venus", "Earth", "Mars", "Jupiter"];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let planet = cx.state("planet", || None::<usize>);
    let land = planet.setter();
    let said = planet.get().map_or("Nowhere to go yet".to_owned(), |place| format!("Off to {}", PLANETS[place]));
    rsx! {
        <column gap=10>
            <row>
                {select(SelectProps {
                    name: "planet".into(),
                    options: PLANETS.map(Arc::from).to_vec(),
                    selected: *planet.get(),
                    placeholder: "Pick a planet".into(),
                    width: 220.0,
                    on_select: Callback::new(move |place| land.set(Some(place))),
                })}
            </row>
            <text key="said" font_size={theme.text_size} color={theme.muted}>{said}</text>
        </column>
    }
}
