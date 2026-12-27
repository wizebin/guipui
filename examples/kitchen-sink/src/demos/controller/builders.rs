use guipui::component::Cx;
use guipui::element::{Element, column, text};
use guipui_macros::component;
use guipui_widgets::controls::switch;
use guipui_widgets::theme::theme;

use crate::app::{Msg, Pads};
use crate::kit::pad::pad;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let pads = cx.context::<Pads>().map(|pads| Pads::clone(&pads)).unwrap_or_default();
    let none = pads.connected.is_empty().then(|| {
        text("Connect a controller, then press something on it.").font_size(theme.text_size).color(theme.muted)
    });
    column().gap(16).child(none).children(pads.connected.iter().map(|held| pad(&theme, held))).child(
        switch(&theme, pads.kept, "Keep it from moving the focus").key("keep").on_press(Msg::KeepPads(!pads.kept)),
    )
}
