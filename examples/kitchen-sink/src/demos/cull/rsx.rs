use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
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
    rsx! {
        <column>
            {panel(&theme)
                .pad(10)
                .child(rsx! { <text font_size=14 color={theme.text}>{LINES[place % 3]}</text> })
                .child(rsx! {
                    <row align={Align::Center}>
                        {checkbox(&theme, *read.get(), format!("Read {place}")).key("read").on_press(read.toggle())}
                    </row>
                })}
        </column>
    }
}

#[component]
pub fn demo() -> Element<Msg> {
    let messages =
        (0..400usize).map(|place| rsx! { <column key={format!("m-{place}")}><message place={place} /></column> });
    rsx! { <scroll key="messages" height=300 gap=8>{messages.collect::<Vec<Element<Msg>>>()}</scroll> }.cull()
}
