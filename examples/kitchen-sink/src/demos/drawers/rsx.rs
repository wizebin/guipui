use guipui::component::Cx;
use guipui::element::Element;
use guipui::geometry::Edge;
use guipui::style::Length;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::drawer::{DrawerProps, drawer};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const EDGES: [(Edge, &str); 4] =
    [(Edge::Left, "Left"), (Edge::Right, "Right"), (Edge::Top, "Top"), (Edge::Bottom, "Bottom")];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let open = cx.state("open", || false);
    let edge = cx.state("edge", || Edge::Left);
    let props = DrawerProps {
        name: "places".into(),
        label: "Places".into(),
        edge: *edge.get(),
        open: *open.get(),
        size: 180.0,
        on_change: open.setter().into(),
    };
    let shelf = rsx! {
        <column pad=12 gap=8>
            {["Home", "Library", "Settings"].map(|name| {
                button(&theme, name, Tone::Plain).key(name).width(Length::Fill(1.0)).on_press(open.set(false))
            })}
        </column>
    };
    let page = rsx! {
        <column fill pad=20 gap=14 background={theme.raised}>
            <text color={theme.text}>"Open one, or pull the last one out from its edge."</text>
            <row gap=8>
                {EDGES.map(|(side, name)| {
                    let tone = if side == *edge.get() { Tone::Primary } else { Tone::Plain };
                    button(&theme, name, tone).key(format!("from-{name}")).on_press((edge.set(side), open.set(true)))
                })}
            </row>
        </column>
    };
    rsx! {
        <column height=320 radius={theme.radius} clip>
            {drawer(props, shelf, page)}
        </column>
    }
}
