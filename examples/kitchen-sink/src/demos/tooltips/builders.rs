use guipui::component::Cx;
use guipui::element::{Element, column, row, text};
use guipui::style::{Align, Float};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::badge::avatar;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let near = cx.state("near", || false);
    let (over, reached) = (near.setter(), near.setter());
    let about = column()
        .gap(2)
        .child(text("Fern Hollow").font_size(14).weight(600).color(theme.text))
        .child(text("Joined in spring").font_size(12).color(theme.muted));
    let card = row()
        .key("card")
        .pad(12)
        .gap(12)
        .align(Align::Center)
        .paint(theme.boxed(theme.raised, theme.line))
        .float(Float::right().gap(8).align(Align::Center))
        .child(avatar(&theme, "Fern Hollow", 40.0))
        .child(about);
    let words = button(&theme, "Words only", Tone::Plain).key("words");
    let whole = button(&theme, "A whole card", Tone::Plain)
        .key("whole")
        .on_hover(move |on| over.set(on))
        .on_focus(move |on| reached.set(on))
        .child(near.get().then_some(card));
    row().gap(12).child(words.hint("This is all it takes: .hint(\"words\")")).child(whole)
}
