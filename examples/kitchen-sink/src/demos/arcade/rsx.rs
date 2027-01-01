use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::Element;
use guipui::paint::Color;
use guipui::style::{Align, Justify, Length};
use guipui_macros::{component, rsx};
use guipui_wgpu::draws::drawn_by;
use guipui_widgets::controls::{Tone, button, slider};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;
use crate::kit::arcade::{Arcade, DARK, LAMPS, LIGHTS};

fn light(theme: &Theme, place: usize, chosen: bool) -> Element<Msg> {
    let (name, color) = LIGHTS[place];
    rsx! {
        <row key={name} pad=9 gap=10 align={Align::Center} radius=8 role={Role::Radio} checked={chosen} focusable
            background={if chosen { theme.raised } else { theme.surface }}>
            <column size=(18, 18) radius=9 background={color} />
            <text font_size=16 color={theme.text}>{name}</text>
        </row>
    }
}

fn lamp(place: usize, lit: bool, color: Color) -> Element<Msg> {
    let (back, ink) = if lit { (color, DARK) } else { (Color::WHITE.with_alpha(0.12), Color::WHITE) };
    let number = place + 1;
    rsx! {
        <stack key={format!("lamp-{number}")} label={format!("Lamp {number}")} role={Role::Switch} checked={lit} focusable
            size=(84, 84) radius=42 center_content background={back}>
            <text font_size=32 weight=700 color={ink}>{format!("{number}")}</text>
        </stack>
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let arcade = cx.state("arcade", Arcade::default).get().clone();
    let (chosen, speed) = (cx.state("light", || 4usize), cx.state("speed", || 0.3f32));
    let lit = cx.state("lit", || [false; LAMPS]);
    let color = LIGHTS[*chosen.get()].1;
    arcade.set(*speed.get(), color);

    let lights: Vec<Element<Msg>> = LIGHTS
        .iter()
        .enumerate()
        .map(|(place, _)| {
            light(&theme, place, place == *chosen.get()).on_press(chosen.update(move |chosen| *chosen = place))
        })
        .collect();
    let lamps: Vec<Element<Msg>> = lit
        .get()
        .iter()
        .enumerate()
        .map(|(place, on)| lamp(place, *on, color).on_press(lit.update(move |lit| lit[place] = !lit[place])))
        .collect();
    let count = lit.get().iter().filter(|on| **on).count();
    rsx! {
        <column gap=14>
            <stack key="arcade" role={Role::Image} height=440 radius={theme.radius} clip
                label="An arcade cabinet with a rounded screen, and a ball with lamps round it">
                {drawn_by(arcade.clone())}
                <panel of={arcade.screen()} background={theme.surface}>
                    <row pad=28 gap=18 fill>
                        <scroll key="lights" width=150 label="Lights">{lights}</scroll>
                        <column width={Length::Fill(1.0)} gap=16>
                            <text font_size=22 weight=600 color={theme.text}>"The ball"</text>
                            {slider(&theme, *speed.get(), speed.setter()).key("speed").label("How fast it turns")}
                            <text font_size=18 color={theme.text}>{format!("{count} of {LAMPS} lit")}</text>
                            {button(&theme, "Put them out", Tone::Danger).key("out").on_press(lit.set([false; LAMPS]))}
                        </column>
                    </row>
                </panel>
                <panel of={arcade.round()} background={DARK}>
                    <row fill pad_xy=(18, 0) justify={Justify::SpaceBetween} align={Align::Center}>{lamps}</row>
                </panel>
            </stack>
            <text font_size={theme.text_size} color={theme.muted}>
                "Press the lamps as they come round. The cabinet's screen has the lights, and how fast the ball turns."
            </text>
        </column>
    }
}
