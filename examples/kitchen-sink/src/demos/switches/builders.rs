use guipui::component::Cx;
use guipui::element::{Element, column, text};
use guipui_macros::component;
use guipui_widgets::controls::switch;
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let wifi = cx.state("wifi", || true);
    let hotspot = cx.state("hotspot", || false);
    let (on, sharing) = (*wifi.get(), *hotspot.get());
    let said = match (on, sharing) {
        (_, true) => "Connected and sharing",
        (true, false) => "Connected",
        (false, false) => "Offline",
    };
    let share = switch(&theme, sharing, "Share it with others").key("hotspot");
    column()
        .gap(8)
        .child(switch(&theme, on, "Wireless").key("wifi").on_press((wifi.toggle(), hotspot.set(false))))
        .child(share.on_press((hotspot.toggle(), wifi.set(true))))
        .child(text(said).key("said").font_size(theme.text_size).color(theme.muted))
}
