use guipui::component::Cx;
use guipui::element::{Element, column, text, wrap};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::{Theme, theme};
use guipui_window::Buzz;

use crate::app::Msg;
use crate::kit::notes::NOTES;

const BUZZES: [(&str, Buzz); 7] = [
    ("Tick", Buzz::Tick),
    ("Tap", Buzz::Tap),
    ("Bump", Buzz::Bump),
    ("Thud", Buzz::Thud),
    ("Success", Buzz::Success),
    ("Warning", Buzz::Warning),
    ("Failure", Buzz::Failure),
];

fn note(theme: &Theme, name: &str, speed: f32) -> Element<Msg> {
    button(theme, name, Tone::Primary).key(format!("note-{name}")).on_press(Msg::Note(speed))
}

fn buzz(theme: &Theme, name: &str, buzz: Buzz) -> Element<Msg> {
    button(theme, name, Tone::Plain).key(format!("buzz-{name}")).on_press(Msg::Buzz(buzz))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    column()
        .gap(16)
        .child(wrap().gap(8).children(NOTES.map(|(name, speed)| note(&theme, name, speed))))
        .child(text("On a phone, these are felt.").font_size(theme.text_size).color(theme.muted))
        .child(wrap().gap(8).children(BUZZES.map(|(name, kind)| buzz(&theme, name, kind))))
}
