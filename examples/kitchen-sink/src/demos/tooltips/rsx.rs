use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::{Align, Float};
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::badge::avatar;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let near = cx.state("near", || false);
    let (over, reached) = (near.setter(), near.setter());
    let card = near.get().then(|| {
        rsx! {
            <row
                key="card"
                pad=12
                gap=12
                align={Align::Center}
                paint={theme.boxed(theme.raised, theme.line)}
                float={Float::right().gap(8).align(Align::Center)}
            >
                {avatar(&theme, "Fern Hollow", 40.0)}
                <column gap=2>
                    <text font_size=14 weight=600 color={theme.text}>"Fern Hollow"</text>
                    <text font_size=12 color={theme.muted}>"Joined in spring"</text>
                </column>
            </row>
        }
    });
    rsx! {
        <row gap=12>
            {button(&theme, "Words only", Tone::Plain).key("words").hint("This is all it takes: .hint(\"words\")")}
            {button(&theme, "A whole card", Tone::Plain)
                .key("whole")
                .on_hover(move |on| over.set(on))
                .on_focus(move |on| reached.set(on))
                .child(card)}
        </row>
    }
}
