use guipui::access::Role;
use guipui::element::{Element, column, painted, row, scroll, spacer, text};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::canvas::Painter;
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button, caption, divider, icon_button, tabs};
use guipui_widgets::theme::Theme;

use crate::app::{App, Msg};
use crate::format::{Endian, Meaning, meanings};
use crate::highlight::Highlight;
use crate::overview::Kind;
use crate::place::{size, written};
use crate::view::{MONO, words};

const WIDTH: f32 = 320.0;

pub fn panel(app: &App) -> Element<Msg> {
    let theme = &app.theme;
    scroll()
        .key("panel")
        .width(WIDTH)
        .height(Length::Fill(1.0))
        .shrink(0)
        .pad(14)
        .gap(10)
        .background(theme.surface)
        .child(heading(theme, "Selection"))
        .child(words(theme, app.told_selection()).color(theme.muted))
        .child(tabs(theme, &["Little endian", "Big endian"], usize::from(app.endian == Endian::Big), Msg::SetEndian))
        .children(selected(app).into_iter().map(|meaning| fact(theme, meaning)))
        .child(divider(theme))
        .child(
            row()
                .width(Length::Fill(1.0))
                .align(Align::Center)
                .child(heading(theme, "Highlights"))
                .child(spacer())
                .child(button(theme, "Add", Tone::Quiet).key("add-highlight").on_press(Msg::NewHighlight)),
        )
        .child(app.highlights.is_empty().then(|| {
            caption(theme, "Select some bytes and press Highlight to give them a colour, a name and a format.")
        }))
        .children(app.highlights.iter().map(|it| highlight(theme, it)))
        .child(divider(theme))
        .child(heading(theme, "What's in the file"))
        .children(legend(app))
}

fn heading(theme: &Theme, title: &str) -> Element<Msg> {
    words(theme, title).weight(700).role(Role::Heading).level(2)
}

fn selected(app: &App) -> Vec<Meaning> {
    let range = app.selection();
    let Some(document) = app.document.as_ref().filter(|_| !range.is_empty()) else {
        return Vec::new();
    };
    let read = |end: u64| document.now().bytes(range.start..end).unwrap_or_default();
    let chosen = read(range.end.min(range.start + 80));
    let ahead = read(range.start + 8);
    if chosen.is_empty() { Vec::new() } else { meanings(&chosen, &ahead, app.endian) }
}

fn fact(theme: &Theme, meaning: Meaning) -> Element<Msg> {
    let missing = meaning.words.is_none();
    let shown = meaning.words.unwrap_or_else(|| "Not possible here".to_owned());
    row()
        .width(Length::Fill(1.0))
        .gap(10)
        .child(text(meaning.name).width(112).shrink(0).font_size(12).color(theme.muted))
        .child(
            text(shown)
                .key(format!("meaning-{}", meaning.name))
                .expand(1)
                .font(MONO)
                .font_size(12)
                .color(if missing { theme.muted.with_alpha(0.7) } else { theme.text })
                .selectable(),
        )
}

fn highlight(theme: &Theme, it: &Highlight) -> Element<Msg> {
    let theme = *theme;
    let (id, place) = (it.id, format!("{} to {}, {}", written(it.start), written(it.end - 1), it.format.title()));
    row()
        .key(format!("highlight-{id}"))
        .width(Length::Fill(1.0))
        .align(Align::Center)
        .gap(4)
        .child(
            row()
                .key(format!("show-{id}"))
                .expand(1)
                .gap(10)
                .pad_xy(6, 5)
                .radius(theme.radius)
                .align(Align::Center)
                .hovered(move |paint| paint.background(theme.raised))
                .focused(move |paint| theme.focused(paint))
                .on_press(Msg::ShowHighlight(id))
                .label(format!("Go to {}", it.name))
                .description(place.clone())
                .child(column().size(12, 12).shrink(0).radius(3).background(it.tint.color()).decorative())
                .child(
                    column()
                        .expand(1)
                        .gap(2)
                        .child(words(&theme, it.name.as_str()).truncate())
                        .child(caption(&theme, place).truncate()),
                ),
        )
        .child(
            icon_button(&theme, &format!("Edit {}", it.name), painted(theme.muted, pencil).size(16, 16).decorative())
                .key(format!("edit-{id}"))
                .on_press(Msg::EditHighlight(id)),
        )
        .child(
            icon_button(&theme, &format!("Delete {}", it.name), painted(theme.muted, cross).size(16, 16).decorative())
                .key(format!("delete-{id}"))
                .on_press(Msg::DeleteHighlight(id)),
        )
}

fn pencil(painter: &mut Painter, color: &Color) {
    let points = [(3.0, 13.0), (4.0, 9.5), (10.8, 2.7), (13.3, 5.2), (6.5, 12.0), (3.0, 13.0)];
    painter.path(&points.map(|(x, y)| Point::new(x, y)), 1.4, *color);
}

fn cross(painter: &mut Painter, color: &Color) {
    painter.line(Point::new(4.0, 4.0), Point::new(12.0, 12.0), 1.5, *color);
    painter.line(Point::new(12.0, 4.0), Point::new(4.0, 12.0), 1.5, *color);
}

fn legend(app: &App) -> Vec<Element<Msg>> {
    let theme = &app.theme;
    let (slices, of) = (&app.survey.slices, app.survey.of);
    if (slices.len() as u64) < of {
        return vec![caption(theme, format!("Looking... {}%", slices.len() as u64 * 100 / of))];
    }
    let mut lines = Vec::new();
    for kind in Kind::ALL {
        let count = slices.iter().filter(|slice| slice.kind == kind).count() as u64;
        if count == 0 {
            continue;
        }
        let part = size((u128::from(app.length()) * u128::from(count) / u128::from(of)) as u64);
        lines.push(
            row()
                .width(Length::Fill(1.0))
                .gap(10)
                .align(Align::Center)
                .child(column().size(12, 12).radius(3).background(kind.color(theme.is_dark())).decorative())
                .child(words(theme, kind.title()).expand(1))
                .child(words(theme, format!("about {part}")).color(theme.muted)),
        );
    }
    lines
}
