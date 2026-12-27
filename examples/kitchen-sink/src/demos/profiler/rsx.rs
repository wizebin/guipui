use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const HOW: &str = "Press a bar to see that frame, and Copy as text for a report to read or to give to a language model. \
                   Shift and F12 opens the profiler in any application.";

fn primes(below: u32) -> usize {
    (2..below).filter(|number| (2..*number).all(|divisor| !number.is_multiple_of(divisor))).count()
}

#[component]
fn slow_count(cx: &mut Cx, below: u32) -> Element<Msg> {
    let theme = theme(cx);
    let words = format!("{} primes below {below}", primes(below));
    rsx! { <text key="primes" font_size={theme.text_size} color={theme.text}>{words}</text> }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let below = cx.state("below", || 2000u32);
    let more = below.update(|below| *below = if *below < 8000 { *below + 1000 } else { 2000 });
    rsx! {
        <column gap=12 max_width=460>
            <row gap=12 align={Align::Center}>
                {button(&theme, "Open or close", Tone::Primary).key("profile").on_press(Msg::Profile)}
                {button(&theme, "Do slow work", Tone::Plain).key("slow").on_press(more)}
            </row>
            <slow_count below={*below.get()} />
            <text font_size={theme.text_size} color={theme.muted}>{HOW}</text>
        </column>
    }
}
