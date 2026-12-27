use guipui::component::Cx;
use guipui::element::{Element, row, text};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let count = cx.state("count", || 0i32);
    let changed = *count.get() != 0;
    row()
        .gap(12)
        .align(Align::Center)
        .child(button(&theme, "Less", Tone::Plain).key("less").on_press(count.update(|count| *count -= 1)))
        .child(text(count.get().to_string()).key("count").font_size(22).color(theme.text))
        .child(button(&theme, "More", Tone::Primary).key("more").on_press(count.update(|count| *count += 1)))
        .child(changed.then(|| button(&theme, "Reset", Tone::Quiet).key("reset").on_press(count.set(0))))
}
