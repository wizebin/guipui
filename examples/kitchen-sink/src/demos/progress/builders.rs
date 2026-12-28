use guipui::component::Cx;
use guipui::element::{Element, column, row};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use guipui_widgets::progress::{level_meter, progress_bar, progress_ring, spinner};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let done = cx.state("done", || 0.35f32);
    let going = cx.state("going", || false);
    let (at, on, more, stop) = (*done.get(), *going.get(), done.setter(), going.setter());
    // An effect runs again whenever what it depends on changes, so each step sets off the next.
    cx.effect("step", (at, on), move |effects| {
        if on && at < 1.0 {
            effects.after(0.05, more.update(|done| *done = (*done + 0.01).min(1.0)));
        } else if on {
            effects.apply(stop.set(false));
        }
    });
    let start = button(&theme, if on { "Pause" } else { "Start" }, Tone::Primary).key("start");
    let over = button(&theme, "Start over", Tone::Quiet).key("over");
    let round = row()
        .gap(20)
        .align(Align::Center)
        .child(progress_ring(&theme, at, 64.0, "Copying"))
        .child(spinner(&theme, 28.0, "Working"))
        .child(start.on_press(going.toggle()))
        .child(over.on_press(done.set(0.0)));
    column()
        .gap(18)
        .max_width(420)
        .child(progress_bar(&theme, Some(at), "Copying"))
        .child(progress_bar(&theme, None, "Looking for updates"))
        .child(level_meter(&theme, at, "Volume"))
        .child(round)
}
