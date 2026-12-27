use guipui::component::Cx;
use guipui::element::{Element, column, row, wrap};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::badge::{badge, count_badge};
use crate::kit::look::Tint;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let waiting = cx.state("waiting", || 3usize);
    let states = [
        ("Draft", Tint::Neutral),
        ("New", Tint::Info),
        ("Paid", Tint::Good),
        ("Due soon", Tint::Warning),
        ("Overdue", Tint::Bad),
    ];
    let inbox = button(&theme, "Inbox", Tone::Plain)
        .key("inbox")
        .on_press(waiting.update(|waiting| *waiting += 40))
        .child(count_badge(&theme, *waiting.get()));
    let read = button(&theme, "Mark all read", Tone::Quiet).key("read").on_press(waiting.set(0));
    column()
        .gap(16)
        .child(wrap().gap(8).children(states.map(|(label, tint)| badge(&theme, label, tint))))
        .child(row().gap(10).align(Align::Center).child(inbox).child(read))
}
