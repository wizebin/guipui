use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::badge::{badge, count_badge};
use crate::kit::look::Tint;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let waiting = cx.state("waiting", || 3usize);
    rsx! {
        <column gap=16>
            <wrap gap=8>
                {badge(&theme, "Draft", Tint::Neutral)}
                {badge(&theme, "New", Tint::Info)}
                {badge(&theme, "Paid", Tint::Good)}
                {badge(&theme, "Due soon", Tint::Warning)}
                {badge(&theme, "Overdue", Tint::Bad)}
            </wrap>
            <row gap=10 align={Align::Center}>
                {button(&theme, "Inbox", Tone::Plain)
                    .key("inbox")
                    .on_press(waiting.update(|waiting| *waiting += 40))
                    .child(count_badge(&theme, *waiting.get()))}
                {button(&theme, "Mark all read", Tone::Quiet).key("read").on_press(waiting.set(0))}
            </row>
        </column>
    }
}
