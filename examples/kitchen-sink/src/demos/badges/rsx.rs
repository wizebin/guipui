use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::{Tint, theme};

use crate::app::Msg;
use guipui_widgets::badge::{badge, count_badge};
use guipui_widgets::toast::banner;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let waiting = cx.state("waiting", || 3usize);
    rsx! {
        <column gap=16>
            {banner(&theme, "There's no connection, so changes stay on this computer.", Tint::Warning)
                .child(button(&theme, "Try again", Tone::Quiet).key("again"))}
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
