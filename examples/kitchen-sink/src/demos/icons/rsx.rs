use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::icons::{Icon, icon};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let shown = Icon::ALL.map(|shape| {
        rsx! {
            <column align={Align::Center} gap=8 pad=12>
                {icon(shape, 24.0, theme.text)}
                <text font_size=12 color={theme.muted}>{format!("{shape:?}")}</text>
            </column>
        }
    });
    rsx! { <tiles min=84 gap=6>{shown.to_vec()}</tiles> }
}
