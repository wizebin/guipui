use std::sync::Arc;

use guipui::access::Role;
use guipui::component::Callback;
use guipui::element::{Element, column, row, spacer};
use guipui::geometry::Axis;
use guipui::group::Group;
use guipui::paint::Color;
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button, caption, field, form_row};
use guipui_widgets::dialog::dialog;
use guipui_widgets::palette::{PaletteProps, palette};
use guipui_widgets::select::{SelectProps, select};
use guipui_widgets::theme::Theme;

use crate::app::{App, Draft, Leaving, Msg, Over};
use crate::format::Format;
use crate::highlight::Tint;
use crate::place::{grouped, read_place, written};
use crate::view::words;

pub fn over(app: &App) -> Option<Element<Msg>> {
    let theme = &app.theme;
    match &app.over {
        Over::Nothing => None,
        Over::GoTo { words, tried } => Some(go_to(app, words, *tried)),
        Over::Highlight(draft) => Some(highlight(app, draft)),
        Over::Unsaved(leaving) => Some(unsaved(theme, leaving)),
        Over::Paste(words) => Some(paste(app, words)),
        Over::Palette(commands) => Some(palette(PaletteProps {
            commands: commands.clone(),
            on_pick: Callback::new(Msg::Run),
            on_close: Callback::new(|()| Msg::Dismiss),
        })),
    }
}

fn buttons() -> Element<Msg> {
    row().width(Length::Fill(1.0)).gap(8).align(Align::Center).child(spacer())
}

fn go_to(app: &App, words: &str, tried: bool) -> Element<Msg> {
    let theme = &app.theme;
    let length = app.length();
    let place = read_place(words, app.head);
    let told = match place.filter(|at| *at < length) {
        Some(at) => format!("{} in hex, {} in decimal", written(at), grouped(at)),
        None => format!("From 0 to {}. Try 1024, 0x400, or +16 from here.", written(length.saturating_sub(1))),
    };
    let problem = match place {
        _ if !tried => None,
        None => Some("That isn't an offset"),
        Some(at) => (at >= length).then_some("That's past the end of the file"),
    };
    let place =
        field(theme, words).key("where").width(Length::Fill(1.0)).autofocus().on_input(Msg::Where).on_submit(Msg::Go);
    let body = column()
        .width(Length::Fill(1.0))
        .gap(12)
        .child(form_row(theme, "Offset", place, problem))
        .child(caption(theme, told).key("told"))
        .child(
            buttons()
                .child(button(theme, "Cancel", Tone::Quiet).key("cancel").on_press(Msg::Dismiss))
                .child(button(theme, "Go", Tone::Primary).key("go").on_press(Msg::Go)),
        );
    dialog(theme, "Go to offset", body, Msg::Dismiss)
}

fn paste(app: &App, words: &str) -> Element<Msg> {
    let theme = &app.theme;
    let place = field(theme, words)
        .key("pasted")
        .width(Length::Fill(1.0))
        .autofocus()
        .on_input(Msg::PasteWords)
        .on_submit(Msg::PasteNow);
    let body = column()
        .width(Length::Fill(1.0))
        .gap(12)
        .child(form_row(theme, "Paste here what goes over the bytes", place, None))
        .child(caption(theme, "In hex, bytes such as 0A FF. In text, any words."))
        .child(
            buttons()
                .child(button(theme, "Cancel", Tone::Quiet).key("cancel").on_press(Msg::Dismiss))
                .child(button(theme, "Paste over", Tone::Primary).key("paste-now").on_press(Msg::PasteNow)),
        );
    dialog(theme, "Paste over", body, Msg::Dismiss)
}

fn unsaved(theme: &Theme, leaving: &Leaving) -> Element<Msg> {
    let told = match leaving {
        Leaving::Close => "The changes will be lost if you close without saving them.",
        _ => "The changes will be lost if you open another file without saving them.",
    };
    let body = column().width(Length::Fill(1.0)).gap(16).child(words(theme, told)).child(
        buttons()
            .child(button(theme, "Cancel", Tone::Quiet).key("cancel").on_press(Msg::Dismiss))
            .child(button(theme, "Don't save", Tone::Danger).key("discard").on_press(Msg::LeaveAnyway))
            .child(button(theme, "Save", Tone::Primary).key("save-first").autofocus().on_press(Msg::SaveAndLeave)),
    );
    dialog(theme, "Save your changes?", body, Msg::Dismiss)
}

fn swatch(theme: &Theme, draft: &Draft, tint: Tint) -> Element<Msg> {
    let theme = *theme;
    let chosen = draft.tint == tint;
    let edge = if chosen { theme.text } else { Color::TRANSPARENT };
    column()
        .key(format!("tint-{}", tint.title()))
        .size(30, 30)
        .pad(4)
        .radius(9)
        .border(2, edge)
        .hovered(move |paint| paint.border(2, theme.muted))
        .focused(move |paint| theme.focused(paint))
        .role(Role::Radio)
        .label(tint.title())
        .hint(tint.title())
        .checked(chosen)
        .on_press(Msg::Change(Draft { tint, ..draft.clone() }))
        .child(column().fill().radius(5).background(tint.color()))
}

fn highlight(app: &App, draft: &Draft) -> Element<Msg> {
    let theme = &app.theme;
    let (from_problem, to_problem) = match draft.range(app.length()) {
        Err(problems) if draft.tried => problems,
        _ => (None, None),
    };
    let edited = |change: fn(&mut Draft, String)| {
        let draft = draft.clone();
        move |words: String| {
            let mut draft = Draft { tried: false, ..draft.clone() };
            change(&mut draft, words);
            Msg::Change(draft)
        }
    };
    let name = field(theme, draft.name.as_str())
        .key("name")
        .width(Length::Fill(1.0))
        .autofocus()
        .placeholder("What is it?")
        .on_input(edited(|draft, words| draft.name = words))
        .on_submit(Msg::KeepHighlight);
    let place = |key: &str, words: &str, change: fn(&mut Draft, String)| {
        field(theme, words).key(key).width(Length::Fill(1.0)).on_input(edited(change)).on_submit(Msg::KeepHighlight)
    };
    let from = place("from", &draft.from, |draft, words| draft.from = words);
    let to = place("to", &draft.to, |draft, words| draft.to = words);
    let tints = row()
        .gap(6)
        .role(Role::RadioGroup)
        .label("Colour")
        .group(Group::list(Axis::Horizontal))
        .children(Tint::ALL.map(|tint| swatch(theme, draft, tint)));
    let format = select(SelectProps {
        name: "highlight-format".into(),
        options: Format::all().map(|format| Arc::from(format.title())).collect(),
        selected: Some(draft.format.place()),
        placeholder: "".into(),
        width: 280.0,
        on_select: Callback::with(draft.clone(), |draft, place| {
            Msg::Change(Draft { format: Format::at(place), ..draft.clone() })
        }),
    })
    .label("Show it as");
    let body = column()
        .width(Length::Fill(1.0))
        .gap(14)
        .child(form_row(theme, "Name", name, None))
        .child(form_row(theme, "Colour", tints, None))
        .child(form_row(theme, "Show it as", format, None))
        .child(
            row()
                .width(Length::Fill(1.0))
                .gap(12)
                .child(column().expand(1).child(form_row(theme, "First byte", from, from_problem)))
                .child(column().expand(1).child(form_row(theme, "Last byte", to, to_problem))),
        )
        .child(
            buttons()
                .child(button(theme, "Cancel", Tone::Quiet).key("cancel").on_press(Msg::Dismiss))
                .child(button(theme, "Keep", Tone::Primary).key("keep").on_press(Msg::KeepHighlight)),
        );
    dialog(theme, if draft.id.is_some() { "Edit highlight" } else { "New highlight" }, body, Msg::Dismiss)
}
