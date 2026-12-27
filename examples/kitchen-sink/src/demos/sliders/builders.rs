use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, row, text};
use guipui::style::Align;
use guipui_macros::component;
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
    let line = || row().gap(12).align(Align::Center);
    let words = |words: String| text(words).color(theme.text).font_size(14);
    let loud = slider(&theme, *volume.get(), volume.setter()).key("volume").label("Volume");
    let warm = slider(&theme, warmth.get() / WARMEST, in_degrees).key("warmth").label("Warmth");
    let count = stepper(&theme, "guests", *guests.get(), (1, 8), guests.setter().into()).label("Guests");
    column()
        .gap(10)
        .max_width(420)
        .child(line().child(loud.expand(1)).child(words(format!("{:.0}% loud", volume.get() * 100.0)).width(90)))
        .child(line().child(warm.expand(1)).child(words(format!("{} degrees", warmth.get())).width(90)))
        .child(line().child(count).child(words("guests".to_owned())))
}
