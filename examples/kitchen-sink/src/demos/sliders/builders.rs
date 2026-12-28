use guipui::component::Cx;
use guipui::element::{Element, column, row, text};
use guipui::style::Align;
use guipui_macros::component;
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
    let line = || row().gap(12).align(Align::Center);
    let words = |words: String| text(words).color(theme.text).font_size(14);
    let loud = slider(&theme, *volume.get(), volume.setter()).key("volume").label("Volume");
    let warm = stepped_slider(&theme, *warmth.get(), WARMTH, warmth.setter()).key("warmth").label("Warmth");
    let count = stepper(&theme, "guests", *guests.get(), (1, 8), guests.setter()).label("Guests");
    column()
        .gap(10)
        .max_width(420)
        .child(line().child(loud.expand(1)).child(words(format!("{:.0}% loud", volume.get() * 100.0)).width(90)))
        .child(line().child(warm.expand(1)).child(words(format!("{} degrees", warmth.get())).width(90)))
        .child(line().child(count).child(words("guests".to_owned())))
}
