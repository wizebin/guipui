use guipui::component::Cx;
use guipui::element::{Element, column, row, scroll, text};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::{checkbox, panel};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const LINES: [&str; 3] = [
    "Short.",
    "A longer message, that takes a line or two of its own depending on how wide the window is just now.",
    "Rows needn't be the same height. That's what cull is for: a list needs them all alike, but builds only those near.",
];

#[component]
fn message(cx: &mut Cx, place: usize) -> Element<Msg> {
    let theme = theme(cx);
    let read = cx.state("read", || false);
    let tick = checkbox(&theme, *read.get(), format!("Read {place}")).key("read").on_press(read.toggle());
    column().child(
        panel(&theme)
            .pad(10)
            .child(text(LINES[place % 3]).font_size(14).color(theme.text))
            .child(row().align(Align::Center).child(tick)),
    )
}

#[component]
pub fn demo() -> Element<Msg> {
    let shown = |place: usize| column().key(format!("m-{place}")).child(message(MessageProps { place }));
    scroll().key("messages").height(300).gap(8).cull().children((0..400).map(shown))
}
