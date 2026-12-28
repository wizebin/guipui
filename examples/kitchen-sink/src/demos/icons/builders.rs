use guipui::component::Cx;
use guipui::element::{Element, column, text, tiles};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::icons::{Icon, icon};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let shown = Icon::ALL.map(|shape| {
        let name = text(format!("{shape:?}")).font_size(12).color(theme.muted);
        column().align(Align::Center).gap(8).pad(12).child(icon(shape, 24.0, theme.text)).child(name)
    });
    tiles(84).gap(6).children(shown)
}
