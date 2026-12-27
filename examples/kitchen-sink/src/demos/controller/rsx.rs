use guipui::component::Cx;
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::switch;
use guipui_widgets::theme::theme;

use crate::app::{Msg, Pads};
use crate::kit::pad::pad;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let pads = cx.context::<Pads>().map(|pads| Pads::clone(&pads)).unwrap_or_default();
    let ask = "Connect a controller, then press something on it.";
    let none = pads.connected.is_empty().then(|| {
        rsx! { <text font_size={theme.text_size} color={theme.muted}>{ask}</text> }
    });
    rsx! {
        <column gap=16>
            {none}
            {pads.connected.iter().map(|held| pad(&theme, held)).collect::<Vec<_>>()}
            {switch(&theme, pads.kept, "Keep it from moving the focus").key("keep").on_press(Msg::KeepPads(!pads.kept))}
        </column>
    }
}
