use guipui::component::{Callback, Cx, Setter, Update};
use guipui::element::{Element, column, row, text};
use guipui::history::{Change, History};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::{Steps, Tone, button, slider, stepped_slider};
use guipui_widgets::number_field::{NumberFieldProps, number_field};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use guipui_widgets::choice::stepper;

const WARMTH: Steps = Steps { least: 5.0, most: 30.0, step: 0.5, say: |degrees| format!("{degrees} degrees") };

#[derive(Clone)]
struct Page {
    wide: f64,
    steps: History<f64>,
}

impl Default for Page {
    fn default() -> Page {
        Page { wide: 120.0, steps: History::default() }
    }
}

fn resize(page: Setter<Page>, to: f64) -> Update {
    page.update(move |page| {
        page.steps.record(Change::new("Resize").run("wide"), page.wide);
        page.wide = to;
    })
}

fn undo(page: Setter<Page>) -> Update {
    page.update(|page| page.wide = page.steps.undo(page.wide).unwrap_or(page.wide))
}

fn let_go(page: Setter<Page>) -> Update {
    page.update(|page| page.steps.end_run_at(&page.wide))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let volume = cx.state("volume", || 0.4f32);
    let warmth = cx.state("warmth", || 21.0f32);
    let guests = cx.state("guests", || 2i32);
    let page = cx.state("page", Page::default);
    let change = page.setter();
    let props = NumberFieldProps::new("wide", "Width", page.get().wide, Callback::new(move |to| resize(change, to)));
    let width =
        number_field(NumberFieldProps { least: 1.0, most: 400.0, ..props }).width(160).on_let_go(let_go(change));
    let back = button(&theme, "Undo", Tone::Plain)
        .key("undo-wide")
        .disabled(!page.get().steps.can_undo())
        .on_press(undo(change));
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
        .child(line().child(width).child(back))
        .child(line().child(count).child(words("guests".to_owned())))
}
