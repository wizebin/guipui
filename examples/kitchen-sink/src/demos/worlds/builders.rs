use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, column, row, stack, text, wrap};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::style::Align;
use guipui_macros::component;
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
        let picture = stack().width(44).height(44).role(Role::Image).label(kind.name).child(portrait(place));
        let name = text(kind.name).font_size(theme.text_size).color(theme.text);
        row().gap(8).align(Align::Center).child(picture).child(name)
    });
    let stage = stack()
        .key("world")
        .role(Role::Image)
        .label("A house in a small world of blocks")
        .height(420)
        .background(theme.raised)
        .on_pointer(follow)
        .child(drawn_by(world));
    column()
        .gap(14)
        .child(stage)
        .child(
            text("Drag to turn it. Those in the house are outlined where its walls hide them.")
                .font_size(theme.text_size)
                .color(theme.muted),
        )
        .child(
            row()
                .gap(12)
                .align(Align::Center)
                .child(text(format!("{hour:02}:00")).width(52).color(theme.text))
                .child(slider(&theme, *day.get(), day.setter()).key("day").label("Time of day").width(260)),
        )
        .child(
            wrap()
                .gap(16)
                .align(Align::Center)
                .child(
                    switch(&theme, *shadows.get(), "Shadows").key("shadows").on_press(shadows.update(|on| *on = !*on)),
                )
                .child(switch(&theme, *foggy.get(), "Fog").key("foggy").on_press(foggy.update(|on| *on = !*on)))
                .child(switch(&theme, *open.get(), "No roof").key("open").on_press(open.update(|on| *on = !*on)))
                .child(
                    switch(&theme, *playing.get(), "Playing").key("playing").on_press(playing.update(|on| *on = !*on)),
                ),
        )
        .child(wrap().gap(18).children(portraits))
}
