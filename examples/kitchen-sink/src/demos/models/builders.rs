use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, column, stack, text, wrap};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::style::Align;
use guipui_macros::component;
use guipui_wgpu::draws::drawn_by;
use guipui_widgets::controls::{Tone, button, switch};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::creature::{Creature, KINDS};
use guipui_widgets::choice::segmented;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let creature = cx.context::<Creature>().map(|creature| (*creature).clone()).unwrap_or_default();
    let (shown, doing) = (cx.state("shown", || 0), cx.state("doing", || 1));
    let (playing, held) = (cx.state("playing", || true), cx.state("held", || false).setter());
    let tricks = cx.state("tricks", || 0);
    let kind = &KINDS[*shown.get()];
    let (_, looping) = kind.loops[*doing.get()];
    creature.show(*shown.get(), looping, *playing.get(), theme.raised);
    let (turned, performer) = (creature.clone(), creature.clone());
    let follow = move |event: &PointerEvent| {
        turned.follow(event);
        (event.phase != PointerPhase::Move).then(|| held.set(event.phase == PointerPhase::Down))
    };
    let perform = tricks.update(move |count| {
        performer.perform();
        *count += 1;
    });
    let name = kind.name;
    let words = column()
        .pad(14)
        .gap(2)
        .child(text(name).font_size(18).weight(600).color(theme.text))
        .child(text(creature.about()).font_size(12).color(theme.muted));
    let stage = stack()
        .key("stage")
        .role(Role::Image)
        .label(format!("{name} in 3D"))
        .height(340)
        .background(theme.raised)
        .on_pointer(follow)
        .child(drawn_by(creature.clone()))
        .child(words);
    let creatures = KINDS.iter().enumerate().map(|(place, kind)| {
        let tone = if place == *shown.get() { Tone::Primary } else { Tone::Plain };
        button(&theme, kind.name, tone).key(kind.name).on_press(shown.set(place))
    });
    let moves = segmented(&theme, "doing", &kind.loops.map(|(label, _)| label), *doing.get(), doing.setter());
    let plays = switch(&theme, *playing.get(), "Playing").key("playing").on_press(playing.update(|on| *on = !*on));
    column()
        .gap(14)
        .child(stage)
        .child(text("Drag to turn it, and press it to see its trick.").font_size(theme.text_size).color(theme.muted))
        .child(wrap().gap(8).children(creatures))
        .child(
            wrap()
                .gap(12)
                .align(Align::Center)
                .child(moves)
                .child(button(&theme, kind.trick.0, Tone::Plain).key("trick").on_press(perform))
                .child(plays),
        )
}
