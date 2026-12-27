use guipui::component::Cx;
use guipui::element::{Element, input};
use guipui::style::{Align, Length};
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const FIELDS: [(&str, &str, &str); 3] = [
    ("host", "Host", "db.garden.test"),
    ("url", "Address", "https://garden.test/plants"),
    ("mail", "Sender", "robin@garden.test"),
];
const HOW: &str = "Double click garden, then press Cmd or Ctrl and D to add the next one, on into the other fields. \
                   Alt and a click adds a cursor anywhere, and Escape goes back to one.";

#[component]
fn linked(cx: &mut Cx, name: &'static str, label: &'static str, start: &'static str) -> Element<Msg> {
    let theme = theme(cx);
    let words = cx.state("words", || start.to_owned());
    let write = words.setter();
    let field = input(words.get())
        .key(name)
        .label(label)
        .cursor_group("addresses")
        .font_size(theme.text_size)
        .pad(10)
        .width(Length::Fill(1.0))
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .on_change(move |text| write.set(text.to_owned()));
    rsx! {
        <row gap=10 align={Align::Center}>
            <text width=70 font_size={theme.text_size} color={theme.muted}>{label}</text>
            {field}
        </row>
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    rsx! {
        <column gap=10 max_width=460>
            {FIELDS.map(|(name, label, start)| rsx! { <linked name={name} label={label} start={start} /> }).to_vec()}
            <text font_size={theme.text_size} color={theme.muted}>{HOW}</text>
        </column>
    }
}
