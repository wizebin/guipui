use guipui::component::Cx;
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::switch;
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let wifi = cx.state("wifi", || true);
    let hotspot = cx.state("hotspot", || false);
    let (on, sharing) = (*wifi.get(), *hotspot.get());
    rsx! {
        <column gap=8>
            {switch(&theme, on, "Wireless").key("wifi").on_press((wifi.toggle(), hotspot.set(false)))}
            {switch(&theme, sharing, "Share it with others").key("hotspot").on_press((hotspot.toggle(), wifi.set(true)))}
            <text key="said" font_size={theme.text_size} color={theme.muted}>
                {match (on, sharing) {
                    (_, true) => "Connected and sharing",
                    (true, false) => "Connected",
                    (false, false) => "Offline",
                }}
            </text>
        </column>
    }
}
