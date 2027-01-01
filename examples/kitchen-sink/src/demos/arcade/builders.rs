use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, column, panel, row, scroll, stack, text};
use guipui::paint::Color;
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_wgpu::draws::drawn_by;
use guipui_widgets::controls::{Tone, button, slider};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;
use crate::kit::arcade::{Arcade, DARK, LAMPS, LIGHTS};

fn light(theme: &Theme, place: usize, chosen: bool) -> Element<Msg> {
    let (name, color) = LIGHTS[place];
    row()
        .key(name)
        .pad(9)
        .gap(10)
        .align(Align::Center)
        .radius(8)
        .role(Role::Radio)
        .checked(chosen)
        .focusable(true)
        .background(if chosen { theme.raised } else { theme.surface })
        .child(column().size(18, 18).radius(9).background(color))
        .child(text(name).font_size(16).color(theme.text))
}

fn lamp(place: usize, lit: bool, color: Color) -> Element<Msg> {
    let (back, ink) = if lit { (color, DARK) } else { (Color::WHITE.with_alpha(0.12), Color::WHITE) };
    stack()
        .key(format!("lamp-{}", place + 1))
        .label(format!("Lamp {}", place + 1))
        .role(Role::Switch)
        .checked(lit)
        .focusable(true)
        .size(84, 84)
        .radius(42)
        .center_content()
        .background(back)
        .child(text(format!("{}", place + 1)).font_size(32).weight(700).color(ink))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let arcade = cx.state("arcade", Arcade::default).get().clone();
    let (chosen, speed) = (cx.state("light", || 4usize), cx.state("speed", || 0.3f32));
    let lit = cx.state("lit", || [false; LAMPS]);
    let color = LIGHTS[*chosen.get()].1;
    arcade.set(*speed.get(), color);

    let lights = LIGHTS.iter().enumerate().map(|(place, _)| {
        light(&theme, place, place == *chosen.get()).on_press(chosen.update(move |chosen| *chosen = place))
    });
    let lamps = lit
        .get()
        .iter()
        .enumerate()
        .map(|(place, on)| lamp(place, *on, color).on_press(lit.update(move |lit| lit[place] = !lit[place])));
    let count = lit.get().iter().filter(|on| **on).count();
    let controls = column()
        .width(Length::Fill(1.0))
        .gap(16)
        .child(text("The ball").font_size(22).weight(600).color(theme.text))
        .child(slider(&theme, *speed.get(), speed.setter()).key("speed").label("How fast it turns"))
        .child(text(format!("{count} of {LAMPS} lit")).font_size(18).color(theme.text))
        .child(button(&theme, "Put them out", Tone::Danger).key("out").on_press(lit.set([false; LAMPS])));
    let screen = panel(arcade.screen()).background(theme.surface).child(
        row()
            .pad(28)
            .gap(18)
            .fill()
            .child(scroll().key("lights").width(150).label("Lights").children(lights))
            .child(controls),
    );
    let round = panel(arcade.round())
        .background(DARK)
        .child(row().fill().pad_xy(18, 0).justify(Justify::SpaceBetween).align(Align::Center).children(lamps));
    column()
        .gap(14)
        .child(
            stack()
                .key("arcade")
                .role(Role::Image)
                .label("An arcade cabinet with a rounded screen, and a ball with lamps round it")
                .height(440)
                .radius(theme.radius)
                .clip()
                .child(drawn_by(arcade.clone()))
                .child(screen)
                .child(round),
        )
        .child(
            text(
                "Press the lamps as they come round. The cabinet's screen has the lights, and how fast the ball turns.",
            )
            .font_size(theme.text_size)
            .color(theme.muted),
        )
}
