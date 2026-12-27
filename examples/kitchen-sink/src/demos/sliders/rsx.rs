use guipui::component::{Callback, Cx};
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::slider;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::choice::stepper;

const WARMEST: f32 = 30.0;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let volume = cx.state("volume", || 0.4f32);
    let warmth = cx.state("warmth", || 21.0f32);
    let guests = cx.state("guests", || 2i32);
    let warm = warmth.setter();
    // Whole degrees only: a slider gives a fraction, and what's kept is up to you.
    let in_degrees = Callback::new(move |along: f32| warm.set((along * WARMEST).round()));
    rsx! {
        <column gap=10 max_width=420>
            <row gap=12 align={Align::Center}>
                {slider(&theme, *volume.get(), volume.setter()).key("volume").label("Volume").expand(1)}
                <text width=90 color={theme.text} font_size=14>{format!("{:.0}% loud", volume.get() * 100.0)}</text>
            </row>
            <row gap=12 align={Align::Center}>
                {slider(&theme, warmth.get() / WARMEST, in_degrees).key("warmth").label("Warmth").expand(1)}
                <text width=90 color={theme.text} font_size=14>{warmth.get()}" degrees"</text>
            </row>
            <row gap=12 align={Align::Center}>
                {stepper(&theme, "guests", *guests.get(), (1, 8), guests.setter().into()).label("Guests")}
                <text color={theme.text} font_size=14>"guests"</text>
            </row>
        </column>
    }
}
