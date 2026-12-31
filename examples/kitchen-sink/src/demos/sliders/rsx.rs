use guipui::component::{Callback, Cx, Setter, Update};
use guipui::element::Element;
use guipui::history::{Change, History};
use guipui::style::Align;
use guipui_macros::{component, rsx};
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
    let back = button(&theme, "Undo", Tone::Plain).key("undo-wide").disabled(!page.get().steps.can_undo());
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
                {number_field(NumberFieldProps { least: 1.0, most: 400.0, ..props }).width(160).on_let_go(let_go(change))}
                {back.on_press(undo(change))}
            </row>
            <row gap=12 align={Align::Center}>
                {stepper(&theme, "guests", *guests.get(), (1, 8), guests.setter()).label("Guests")}
                <text color={theme.text} font_size=14>"guests"</text>
            </row>
        </column>
    }
}
