use guipui::access::Live;
use guipui::element::{Element, row, spacer};
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button, field, tabs};

use crate::app::{App, Finding, Msg};
use crate::find::Way;
use crate::view::words;

pub fn finder(app: &App, finding: &Finding) -> Element<Msg> {
    let theme = &app.theme;
    let said = match finding.done {
        Some(done) => format!("Looking... {:.0}%", done * 100.0),
        None => finding.said.clone().unwrap_or_default(),
    };
    let stop = finding.done.map(|_| button(theme, "Stop", Tone::Plain).key("stop").on_press(Msg::StopFinding));
    row()
        .width(Length::Fill(1.0))
        .shrink(0)
        .pad_xy(12, 6)
        .gap(8)
        .align(Align::Center)
        .background(theme.surface)
        .on_back(Msg::CloseFind)
        .child(tabs(theme, &["Text", "Hex"], usize::from(finding.hex), |place| Msg::FindHex(place == 1)))
        .child(
            field(theme, finding.words.as_str())
                .key("find")
                .width(320)
                .label("Find")
                .placeholder(if finding.hex { "Bytes in hex, such as 0A FF" } else { "Text to find" })
                .on_input(Msg::FindWords)
                .on_submit(Msg::Find(Way::Next)),
        )
        .child(button(theme, "Previous", Tone::Plain).key("previous").on_press(Msg::Find(Way::Previous)))
        .child(button(theme, "Next", Tone::Plain).key("next").on_press(Msg::Find(Way::Next)))
        .child(stop)
        .child(row().live(Live::Polite).child(words(theme, said).key("found").color(theme.muted)))
        .child(spacer())
        .child(button(theme, "Close", Tone::Quiet).key("close-find").on_press(Msg::CloseFind))
}
