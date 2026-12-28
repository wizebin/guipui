use std::sync::Arc;

use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, row, text};
use guipui_macros::component;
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
    let choice = select(SelectProps {
        placeholder: "Pick a planet".into(),
        width: 220.0,
        ..SelectProps::new(
            "planet",
            PLANETS.map(Arc::from).to_vec(),
            *planet.get(),
            Callback::new(move |place| land.set(Some(place))),
        )
    });
    column()
        .gap(10)
        .child(row().child(choice))
        .child(text(said).key("said").font_size(theme.text_size).color(theme.muted))
}
