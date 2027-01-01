use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::{Align, Justify, Length};
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button, checkbox, field, slider, switch};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;
use crate::kit::cube::{CubeProps, Spin, cube, facing};

const SIZE: f32 = 210.0;

fn side(theme: &Theme, title: &str, controls: Vec<Element<Msg>>) -> Element<Msg> {
    rsx! {
        <column pad=18 gap=14 align={Align::Center} justify={Justify::Center}>
            <text font_size={theme.text_size + 3.0} color={theme.text}>{title}</text>
            {controls}
        </column>
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let spin = cx.state("spin", || Spin::new(facing(0)));
    let pressed = cx.state("pressed", || 0);
    let loud = cx.state("loud", || 0.4f32);
    let name = cx.state("name", String::new);
    let (lamp, fan) = (cx.state("lamp", || true), cx.state("fan", || false));
    let sure = cx.state("sure", || false);
    let write = name.setter();
    let count = format!("Pressed {}", pressed.get());
    let volume = slider(&theme, *loud.get(), loud.setter()).key("volume").label("Volume");
    let paint = theme.boxed(theme.surface.with_alpha(1.0), theme.line);
    let press = button(&theme, count, Tone::Primary).key("press").on_press(pressed.update(|count| *count += 1));
    let level = rsx! { <text color={theme.muted}>{format!("{:.0}%", loud.get() * 100.0)}</text> };
    let called = field(&theme, name.get()).key("name").label("Name").width(Length::Fill(1.0));
    let light = switch(&theme, *lamp.get(), "Lamp").key("lamp").on_press(lamp.update(|on| *on = !*on));
    let air = switch(&theme, *fan.get(), "Fan").key("fan").on_press(fan.update(|on| *on = !*on));
    let up = checkbox(&theme, *sure.get(), "This side up").key("sure").on_press(sure.update(|on| *on = !*on));
    let turns = ["Front", "Right", "Back", "Left", "Top", "Bottom"].into_iter().enumerate().map(|(place, label)| {
        let turn = spin.update(move |spin| spin.send(facing(place)));
        button(&theme, label, Tone::Plain).key(label).on_press(turn)
    });
    rsx! {
        <column gap=8 align={Align::Center}>
            <cube name="cube" size={SIZE} spin={spin.get().clone()} paint={paint}>
                {side(&theme, "Front", vec![press])}
                {side(&theme, "Volume", vec![volume, level])}
                {side(&theme, "Name", vec![called.on_change(move |text| write.set(text.to_owned()))])}
                {side(&theme, "Switches", vec![light, air])}
                {side(&theme, "Top", vec![up])}
                {side(&theme, "You found the bottom", Vec::new())}
            </cube>
            <wrap gap=8 justify={Justify::Center}>{turns.collect::<Vec<_>>()}</wrap>
        </column>
    }
}
