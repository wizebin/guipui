use std::sync::Arc;
use std::sync::atomic::Ordering;

use guipui::component::Callback;
use guipui::element::{Element, column, row, text};
use guipui::geometry::Insets;
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button, field};
use guipui_widgets::select::{SelectProps, select};

use crate::app::{App, Msg, SMALLEST, Underway};
use crate::platform::MADE_UP;
use crate::tree::Measure;
use crate::view::{small, strong};
use crate::words;

const MEASURES: [(Measure, &str); 2] = [(Measure::Disk, "Size on disk"), (Measure::Apparent, "Apparent size")];

pub fn toolbar(app: &App) -> Element<Msg> {
    let theme = app.look.theme;
    let other_theme = if app.look.is_dark { "Light" } else { "Dark" };
    row()
        .key("toolbar")
        .width(Length::Fill(1.0))
        .height(54)
        .shrink(0)
        .pad_xy(12, 0)
        .gap(8)
        .align(Align::Center)
        .background(theme.surface)
        .child(if MADE_UP { made_up(app) } else { open(app) })
        .child(match &app.underway {
            Some(underway) => reading(app, underway),
            None => row()
                .expand(1)
                .width(0)
                .gap(8)
                .align(Align::Center)
                .child(
                    button(&theme, "Reload", Tone::Plain)
                        .key("reload")
                        .shrink(0)
                        .hint("Read every folder again")
                        .on_press(Msg::Reload),
                )
                .child(summary(app)),
        })
        .child(select(SelectProps {
            name: "measure".into(),
            options: MEASURES.iter().map(|(_, name)| Arc::from(*name)).collect(),
            selected: MEASURES.iter().position(|(measure, _)| *measure == app.choices.measure),
            placeholder: "".into(),
            width: 138.0,
            on_select: Callback::new(|place: usize| Msg::Measured(MEASURES[place].0)),
        }))
        .child(select(SelectProps {
            name: "smallest".into(),
            options: SMALLEST.iter().map(|(_, name)| Arc::from(*name)).collect(),
            selected: SMALLEST.iter().position(|(bytes, _)| *bytes == app.choices.smallest),
            placeholder: "".into(),
            width: 146.0,
            on_select: Callback::new(|place: usize| Msg::IgnoreBelow(SMALLEST[place].0)),
        }))
        .child(search(app))
        .child(
            button(&theme, other_theme, Tone::Quiet)
                .key("theme")
                .shrink(0)
                .label(format!("{other_theme} colours"))
                .on_press(Msg::SwitchTheme),
        )
}

fn open(app: &App) -> Element<Msg> {
    button(&app.look.theme, "Open folder", Tone::Plain)
        .key("open")
        .shrink(0)
        .hint("Choose a folder to look through")
        .on_press(Msg::ChooseFolder)
}

fn made_up(app: &App) -> Element<Msg> {
    column().shrink(0).gap(1).child(strong("This disk is made up", 13.0)).child(small(app, "A page can't read yours"))
}

fn summary(app: &App) -> Element<Msg> {
    let Some(loaded) = &app.loaded else { return row() };
    let whole = loaded.arranged.whole();
    let ignored = loaded.arranged.ignored;
    let read = format!("{} read in {}", words::files(whole.files + ignored.files), words::took(loaded.took));
    column().margin(Insets::symmetric(6.0, 0.0)).gap(1).expand(1).width(0).child(small(app, read).truncate()).child(
        (ignored.files > 0).then(|| {
            small(app, format!("{} ({}) ignored", words::files(ignored.files), words::size(ignored.bytes))).truncate()
        }),
    )
}

fn reading(app: &App, underway: &Underway) -> Element<Msg> {
    let theme = app.look.theme;
    let files = underway.progress.files.load(Ordering::Relaxed);
    let bytes = underway.progress.bytes.load(Ordering::Relaxed);
    let bar = underway.fraction().map(|fraction| {
        row()
            .size(90, 6)
            .shrink(0)
            .radius(3)
            .background(theme.line)
            .value(fraction)
            .label("Progress")
            .child(row().radius(3).background(theme.accent).width(90.0 * fraction).height(6))
    });
    row()
        .expand(1)
        .width(0)
        .gap(10)
        .align(Align::Center)
        .child(button(&theme, "Stop", Tone::Primary).key("stop").shrink(0).on_press(Msg::Stop))
        .child(bar)
        .child(
            small(app, format!("Reading {}: {}, {}", underway.name, words::files(files), words::size(bytes)))
                .truncate()
                .expand(1)
                .width(0),
        )
}

fn search(app: &App) -> Element<Msg> {
    let theme = app.look.theme;
    let found = app.loaded.as_ref().and_then(|loaded| loaded.highlight.as_ref()).map(|highlight| highlight.total);
    let count = found.map(|total| match app.match_shown() {
        Some(place) => format!("{place} of {}", words::count(total.files)),
        None => format!("{}, {}", words::files(total.files), words::size(total.bytes)),
    });
    row()
        .shrink(0)
        .gap(6)
        .align(Align::Center)
        .child(
            field(&theme, app.query.words.as_str())
                .key("search")
                .width(if app.query.is_empty() { 200 } else { 150 })
                .label("Highlight by name")
                .hint("Part of a name, or a pattern such as *.log. Enter goes to the next biggest.")
                .placeholder("Highlight by name")
                .on_change(|words| Msg::Search(words.to_owned()))
                .on_submit(Msg::NextMatch),
        )
        .child(count.map(|count| text(count).font_size(12).color(theme.text).shrink(0)))
        .child((!app.query.is_empty()).then(|| {
            row()
                .child(
                    button(&theme, "Next", Tone::Quiet)
                        .key("next")
                        .hint("Go to the next biggest")
                        .on_press(Msg::NextMatch),
                )
                .child(button(&theme, "Clear", Tone::Quiet).key("clear").on_press(Msg::ClearHighlight))
        }))
}
