use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Steps, slider, stepped_slider};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use guipui_widgets::choice::stepper;

const WARMTH: Steps = Steps { least: 5.0, most: 30.0, step: 0.5, say: |degrees| format!("{degrees} degrees") };

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let volume = cx.state("volume", || 0.4f32);
    let warmth = cx.state("warmth", || 21.0f32);
    let guests = cx.state("guests", || 2i32);
    rsx! {
        <column gap=10 max_width=420>
            <row gap=12 align={Align::Center}>
                {slider(&theme, *volume.get(), volume.setter()).key("volume").label("Volume").expand(1)}
                <text width=90 color={theme.text} font_size=14>{format!("{:.0}% loud", volume.get() * 100.0)}</text>
            </row>
            <row gap=12 align={Align::Center}>
                {stepped_slider(&theme, *warmth.get(), WARMTH, warmth.setter()).key("warmth").label("Warmth").expand(1)}
                <text width=90 color={theme.text} font_size=14>{warmth.get()}" degrees"</text>
            </row>
            <row gap=12 align={Align::Center}>
                {stepper(&theme, "guests", *guests.get(), (1, 8), guests.setter()).label("Guests")}
                <text color={theme.text} font_size=14>"guests"</text>
            </row>
        </column>
    }
}
