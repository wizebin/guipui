use std::sync::Arc;

use guipui::access::Live;
use guipui::component::Callback;
use guipui::element::{Element, column, hscroll, row, spacer, text};
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button, caption};
use guipui_widgets::select::{SelectProps, select};

use crate::app::{App, Leaving, Msg};
use crate::format::Format;
use crate::place::{grouped, size};
use crate::view::PER_ROW;

pub fn toolbar(app: &App) -> Element<Msg> {
    let theme = &app.theme;
    let formats = || Format::all().map(|format| Arc::from(format.title()));
    let right = [Arc::from("Nothing")].into_iter().chain(formats()).collect();
    let widths = [Arc::from("As many as fit")].into_iter().chain(PER_ROW.map(|count| format!("{count} a row").into()));
    let chosen = app.per_row.and_then(|count| PER_ROW.iter().position(|own| *own == count));
    hscroll()
        .width(Length::Fill(1.0))
        .shrink(0)
        .pad_xy(12, 8)
        .gap(8)
        .align(Align::Center)
        .background(theme.surface)
        .child(button(theme, "Open", Tone::Plain).key("open").on_press(Msg::Leave(Leaving::Ask)))
        .child(
            button(theme, "Save", if app.is_unsaved() { Tone::Primary } else { Tone::Plain })
                .key("save")
                .disabled(!app.is_unsaved() || app.busy.is_some())
                .on_press(Msg::Save),
        )
        .child(column().width(8))
        .child(
            select(SelectProps {
                name: "left".into(),
                options: formats().collect(),
                selected: Some(app.format(0).place()),
                placeholder: "".into(),
                width: 230.0,
                on_select: Callback::new(|place| Msg::SetFormat(0, place)),
            })
            .label("Format on the left"),
        )
        .child(
            select(SelectProps {
                name: "right".into(),
                options: right,
                selected: Some(app.formats[1].map_or(0, |format| format.place() + 1)),
                placeholder: "".into(),
                width: 230.0,
                on_select: Callback::new(|place| Msg::SetFormat(1, place)),
            })
            .label("Format on the right"),
        )
        .child(
            select(SelectProps {
                name: "width".into(),
                options: widths.collect(),
                selected: Some(chosen.map_or(0, |place| place + 1)),
                placeholder: "".into(),
                width: 150.0,
                on_select: Callback::new(Msg::SetPerRow),
            })
            .label("Bytes on each row"),
        )
        .child(spacer())
        .child(button(theme, "Go to", Tone::Quiet).key("go-to").on_press(Msg::AskWhere))
        .child(button(theme, "Find", Tone::Quiet).key("open-find").on_press(Msg::OpenFind))
        .child(button(theme, "Highlight", Tone::Plain).key("highlight").on_press(Msg::NewHighlight))
}

pub fn status(app: &App) -> Element<Msg> {
    let theme = &app.theme;
    let said = match app.busy {
        Some(doing) => format!("{doing}..."),
        None => app.status.clone().unwrap_or_default(),
    };
    let facts = app.document.as_ref().map(|document| {
        let changed = match document.changed() {
            0 => "No changes".to_owned(),
            1 => "1 byte changed".to_owned(),
            count => format!("{} bytes changed", grouped(count as u64)),
        };
        row()
            .gap(18)
            .shrink(0)
            .child(caption(theme, app.told_selection()).key("selection"))
            .child(caption(theme, changed).key("changed"))
            .child(caption(theme, size(document.length())).key("size"))
    });
    row()
        .width(Length::Fill(1.0))
        .height(28)
        .shrink(0)
        .pad_xy(12, 0)
        .gap(18)
        .align(Align::Center)
        .background(theme.surface)
        .child(
            row()
                .expand(1)
                .live(Live::Polite)
                .child(text(said).font_size(12).color(theme.muted).truncate().key("said")),
        )
        .child(facts)
}
