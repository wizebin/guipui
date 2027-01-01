use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::Element;
use guipui::event::{PointerEvent, PointerPhase};
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_wgpu::draws::drawn_by;
use guipui_widgets::controls::{slider, switch};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::creature::KINDS;
use crate::kit::world::{Weather, World, portrait};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let world = cx.context::<World>().map(|world| (*world).clone()).unwrap_or_default();
    let day = cx.state("day", || 0.4);
    let (foggy, shadows) = (cx.state("foggy", || false), cx.state("shadows", || true));
    let (open, playing) = (cx.state("open", || false), cx.state("playing", || true));
    let held = cx.state("held", || false).setter();
    world.show(Weather {
        day: *day.get(),
        foggy: *foggy.get(),
        shadows: *shadows.get(),
        open: *open.get(),
        playing: *playing.get(),
    });
    let turned = world.clone();
    let follow = move |event: &PointerEvent| {
        turned.follow(event);
        Some(held.set(event.phase != PointerPhase::Up))
    };
    let hour = (*day.get() * 24.0) as u32 % 24;
    let portraits = KINDS.iter().enumerate().map(|(place, kind)| {
        rsx! {
            <row gap=8 align={Align::Center}>
                <stack width=44 height=44 role={Role::Image} label={kind.name}>{portrait(place)}</stack>
                <text font_size={theme.text_size} color={theme.text}>{kind.name}</text>
            </row>
        }
    });
    rsx! {
        <column gap=14>
            <stack key="world" role={Role::Image} label="A house in a small world of blocks" height=420
                background={theme.raised} on_pointer={follow}>
                {drawn_by(world)}
            </stack>
            <text font_size={theme.text_size} color={theme.muted}>
                "Drag to turn it. Those in the house are outlined where its walls hide them."
            </text>
            <row gap=12 align={Align::Center}>
                <text width=52 color={theme.text}>{format!("{hour:02}:00")}</text>
                {slider(&theme, *day.get(), day.setter()).key("day").label("Time of day").width(260)}
            </row>
            <wrap gap=16 align={Align::Center}>
                {switch(&theme, *shadows.get(), "Shadows").key("shadows").on_press(shadows.update(|on| *on = !*on))}
                {switch(&theme, *foggy.get(), "Fog").key("foggy").on_press(foggy.update(|on| *on = !*on))}
                {switch(&theme, *open.get(), "No roof").key("open").on_press(open.update(|on| *on = !*on))}
                {switch(&theme, *playing.get(), "Playing").key("playing").on_press(playing.update(|on| *on = !*on))}
            </wrap>
            <wrap gap=18>{portraits.collect::<Vec<_>>()}</wrap>
        </column>
    }
}
