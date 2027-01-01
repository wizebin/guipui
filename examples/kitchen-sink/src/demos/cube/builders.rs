use guipui::component::Cx;
use guipui::element::{Element, column, text, wrap};
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button, checkbox, field, slider, switch};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;
use crate::kit::cube::{CubeProps, Spin, cube, facing};

const SIZE: f32 = 210.0;

fn side(theme: &Theme, title: &str) -> Element<Msg> {
    let title = text(title).font_size(theme.text_size + 3.0).color(theme.text);
    column().pad(18).gap(14).align(Align::Center).justify(Justify::Center).child(title)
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
    let front = button(&theme, count, Tone::Primary).key("press").on_press(pressed.update(|count| *count += 1));
    let called = field(&theme, name.get()).key("name").label("Name").width(Length::Fill(1.0));
    let sides = vec![
        side(&theme, "Front").child(front),
        side(&theme, "Volume").child(volume).child(text(format!("{:.0}%", loud.get() * 100.0)).color(theme.muted)),
        side(&theme, "Name").child(called.on_change(move |text| write.set(text.to_owned()))),
        side(&theme, "Switches")
            .child(switch(&theme, *lamp.get(), "Lamp").key("lamp").on_press(lamp.update(|on| *on = !*on)))
            .child(switch(&theme, *fan.get(), "Fan").key("fan").on_press(fan.update(|on| *on = !*on))),
        side(&theme, "Top")
            .child(checkbox(&theme, *sure.get(), "This side up").key("sure").on_press(sure.update(|on| *on = !*on))),
        side(&theme, "You found the bottom"),
    ];
    let turned = spin.get().clone();
    let shown = cube(CubeProps { name: "cube", size: SIZE, spin: turned, paint, children: sides });
    let turns = ["Front", "Right", "Back", "Left", "Top", "Bottom"].into_iter().enumerate().map(|(place, label)| {
        let turn = spin.update(move |spin| spin.send(facing(place)));
        button(&theme, label, Tone::Plain).key(label).on_press(turn)
    });
    column().gap(8).align(Align::Center).child(shown).child(wrap().gap(8).justify(Justify::Center).children(turns))
}
