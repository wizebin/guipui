use guipui::component::Cx;
use guipui::element::{Element, column, list, row, text};
use guipui::paint::Color;
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::code::MONOSPACE;
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;

const LINES: usize = 10_000;
const HINT: &str = "Drag from one line to another, past the edge if you like, then copy. The numbers are left out. \
                    Shift and a press extends it, and Ctrl or \u{2318} and A takes all ten thousand.";

fn said(place: usize) -> (&'static str, String) {
    match place % 7 {
        3 => ("warn", format!("oven {} is slow to warm", place % 5)),
        6 => ("error", format!("loaf {place} was burnt")),
        _ => ("info", format!("loaf {place} came out of oven {}", place % 5)),
    }
}

fn tint(theme: &Theme, level: &str) -> Color {
    match level {
        "warn" => Color::hex(0xe0_a030).with_alpha(0.16),
        "error" => theme.danger.with_alpha(0.22),
        _ => Color::TRANSPARENT,
    }
}

fn line(theme: &Theme, place: usize) -> Element<Msg> {
    let (level, words) = said(place);
    let written = |words: String| text(words).font(MONOSPACE).font_size(12).truncate();
    row()
        .key(format!("line-{place}"))
        .fill()
        .align(Align::Center)
        .gap(12)
        .pad_xy(12, 0)
        .background(tint(theme, level))
        .child(written(format!("{}", place + 1)).width(44).color(theme.muted))
        .child(written(level.to_owned()).width(44).color(theme.muted).selectable())
        .child(written(words).expand(1).color(theme.text).selectable())
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let lines = list(LINES, 22, move |place| line(&theme, place)).key("log").height(286).selection_group();
    column()
        .gap(12)
        .child(column().clip().paint(theme.boxed(theme.background, theme.line)).child(lines))
        .child(text(HINT).font_size(theme.text_size - 1.0).color(theme.muted))
}
