use guipui::component::Cx;
use guipui::element::{Element, column, row, text, wrap};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::style::{Align, Justify};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button, slider, switch};
use guipui_widgets::theme::{Theme, theme};

use crate::app::{Msg, Tube};
use crate::kit::shaders::{dissolve, foil, waves};

const DEEP: Color = Color::hex(0x2b_2350);
const NIGHT: Color = Color::hex(0x12_1a33);
const TEAL: Color = Color::hex(0x0f_766e);

fn card(theme: &Theme, name: &str, about: &str, from: Color, to: Color) -> Element<Msg> {
    column()
        .size(200, 130)
        .pad(16)
        .gap(4)
        .justify(Justify::End)
        .radius(theme.radius)
        .gradient(from, to, 1.0)
        .soft_shadow(Color::BLACK.with_alpha(0.3), Point::new(0.0, 3.0), 10.0)
        .child(text(name).font_size(20).color(Color::WHITE))
        .child(text(about).font_size(12).color(Color::WHITE.with_alpha(0.75)))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let tube = cx.context::<Tube>().is_some_and(|tube| tube.0);
    let waving = cx.state("waving", || false);
    let gone = cx.state("gone", || 0.35f32);
    let pressed = cx.state("pressed", || 0);
    let water = card(&theme, "Water", "Moves with the time", TEAL, NIGHT);
    let water = if *waving.get() { water.effect(waves(4.0)) } else { water };
    let press = button(&theme, format!("Pressed {}", pressed.get()), Tone::Primary)
        .key("press")
        .on_press(pressed.update(|count| *count += 1));
    let burning = column()
        .size(200, 130)
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(10)
        .paint(theme.boxed(theme.raised, theme.line))
        .effect(dissolve(*gone.get()))
        .child(text("Still a button").font_size(theme.text_size).color(theme.text))
        .child(press);
    let cards = wrap()
        .gap(16)
        .child(card(&theme, "Foil", "Follows the pointer", DEEP, NIGHT).effect(foil()))
        .child(water)
        .child(burning);
    let burn = slider(&theme, *gone.get(), gone.setter()).key("burn").label("Burnt away").expand(1);
    column()
        .gap(16)
        .child(cards)
        .child(
            row()
                .gap(12)
                .max_width(420)
                .align(Align::Center)
                .child(text("Burn").font_size(theme.text_size).color(theme.muted))
                .child(burn),
        )
        .child(switch(&theme, *waving.get(), "Make waves").key("waves").on_press(waving.update(|on| *on = !*on)))
        .child(
            switch(&theme, tube, "Show the whole window on an old television").key("tube").on_press(Msg::Tube(!tube)),
        )
}
