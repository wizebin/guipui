use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::Msg;

#[component]
pub fn counter(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let count = cx.state("count", || 0);
    let more = count.update(|count| *count += 1);
    rsx! {
        <row gap=12 align={Align::Center}>
            <text font_size=22 color={theme.text}>{count.get()}</text>
            {button(&theme, "More", Tone::Primary).key("more").on_press(more)}
        </row>
    }
}
