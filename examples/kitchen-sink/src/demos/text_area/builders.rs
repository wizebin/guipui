use guipui::component::Cx;
use guipui::element::{Element, column, input, scroll, text};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const START: &str = "It grows as you type.\nShift and the arrows select, and copy, paste and undo all work.\nPick a word with a double click, then add the next word like it.";

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let note = cx.state("note", || START.to_owned());
    let write = note.setter();
    let words = note.get().split_whitespace().count();
    let area = input(note.get())
        .key("note")
        .label("Note")
        .multiline()
        .placeholder("Write something")
        .font_size(theme.text_size)
        .pad(10)
        .min_height(90)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .on_change(move |text| write.set(text.to_owned()));
    column()
        .gap(8)
        .max_width(460)
        .child(scroll().max_height(180).child(area))
        .child(text(format!("{words} words")).key("words").font_size(theme.text_size).color(theme.muted))
}
