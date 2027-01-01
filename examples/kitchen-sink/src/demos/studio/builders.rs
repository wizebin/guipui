use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, canvas, column, panel, row, scroll, stack, text};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::paint::canvas::Canvas;
use guipui::style::{Align, Length};
use guipui_macros::component;
use guipui_wgpu::draws::drawn_by;
use guipui_widgets::controls::{Tone, button, slider};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;
use crate::kit::studio::{Brush, PAINTS, Studio};

const KEPT: usize = 3;

fn paint(theme: &Theme, place: usize, chosen: bool) -> Element<Msg> {
    let (name, color) = PAINTS[place];
    row()
        .key(name)
        .pad(8)
        .gap(10)
        .align(Align::Center)
        .radius(8)
        .role(Role::Radio)
        .checked(chosen)
        .focusable(true)
        .background(if chosen { theme.raised } else { theme.surface })
        .child(column().size(22, 22).radius(11).background(color))
        .child(text(name).font_size(16).color(theme.text))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let studio = cx.state("studio", Studio::default).get().clone();
    let (chosen, size) = (cx.state("paint", || 0usize), cx.state("size", || 0.3f32));
    let kept = cx.state("kept", Vec::<Canvas>::new);
    let brush = Brush { paint: *chosen.get(), size: *size.get() };
    studio.hold(brush);
    let arm = studio.clone();
    let held = cx.state("held", || false).setter();
    let follow = move |event: &PointerEvent| {
        arm.follow(event);
        Some(held.set(event.phase != PointerPhase::Up))
    };
    let wiped = studio.clone();
    let wipe = chosen.update(move |_| wiped.wipe());
    let painted = studio.clone();
    let keep = kept.update(move |kept| {
        kept.insert(0, Canvas::from((*painted.painting().pixmap()).clone()));
        kept.truncate(KEPT);
    });
    let judged = cx.state("judged", || None::<f32>);
    let covers = studio.clone();
    let judge = judged.update(move |judged| *judged = Some(covers.covered()));
    let verdict = judged.get().map_or("Not judged yet".to_owned(), |part| format!("{:.0}% covered", part * 100.0));

    let paints = PAINTS.iter().enumerate().map(|(place, _)| {
        paint(&theme, place, place == *chosen.get()).on_press(chosen.update(move |chosen| *chosen = place))
    });
    let desk = column()
        .width(Length::Fill(1.0))
        .gap(14)
        .child(text("Brush").font_size(22).weight(600).color(theme.text))
        .child(slider(&theme, *size.get(), size.setter()).key("size").label("Size"))
        .child(stack().height(60).center_content().child(
            column().size(6.0 + brush.size * 50.0, 6.0 + brush.size * 50.0).radius(28).background(brush.color()),
        ))
        .child(button(&theme, "Clean paper", Tone::Danger).key("wipe").on_press(wipe));
    let computer = panel(studio.screen()).background(theme.surface).child(
        row()
            .pad(16)
            .gap(18)
            .fill()
            .child(scroll().key("paints").width(150).label("Paints").children(paints))
            .child(desk),
    );
    let room = stack()
        .key("room")
        .role(Role::Image)
        .label("A room with an easel, a television and a large computer")
        .height(420)
        .radius(theme.radius)
        .clip()
        .on_pointer(follow)
        .child(drawn_by(studio.clone()))
        .child(computer);
    column()
        .gap(14)
        .child(room)
        .child(
            text("Hold the easel to paint, if the arm lets you. The computer's list, slider and button choose the brush.")
                .font_size(theme.text_size)
                .color(theme.muted),
        )
        .child(
            row()
                .gap(12)
                .align(Align::Center)
                .child(canvas(studio.painting()).key("painting").label("The painting").size(160, 100))
                .child(
                    column()
                        .gap(8)
                        .align(Align::Start)
                        .child(button(&theme, "Judge it", Tone::Primary).key("judge").on_press(judge))
                        .child(button(&theme, "Keep a copy", Tone::Plain).key("keep").on_press(keep))
                        .child(text(verdict).font_size(theme.text_size).color(theme.muted)),
                ),
        )
        .child(row().gap(10).children(
            kept.get().iter().map(|copy| canvas(copy).label("A kept painting").size(96, 60)).collect::<Vec<_>>(),
        ))
}
