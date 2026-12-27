use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let count = cx.state("count", || 0i32);
    rsx! {
        <row gap=12 align={Align::Center}>
            {button(&theme, "Less", Tone::Plain).key("less").on_press(count.update(|count| *count -= 1))}
            <text key="count" font_size=22 color={theme.text}>{count.get()}</text>
            {button(&theme, "More", Tone::Primary).key("more").on_press(count.update(|count| *count += 1))}
            {(*count.get() != 0).then(|| button(&theme, "Reset", Tone::Quiet).key("reset").on_press(count.set(0)))}
        </row>
    }
}
