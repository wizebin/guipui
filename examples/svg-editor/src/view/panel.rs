use guipui::element::{Element, column, row, scroll, spacer};
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button, divider};
use guipui_widgets::theme::Theme;

use super::color::{gradient_bar, well};
use super::icons::Icon;
use super::layers::layers;
use super::parts::{choices, icon_button, number_field, pair, section, small, words_field};
use crate::app::commands::Command;
use crate::app::fields::{DASHES, Field, Words};
use crate::app::{App, Msg, Tool};
use crate::gradient::{Gradient, Stop};
use crate::operate::painting::{Cap, Channel, Coat, Join};
use crate::path::{Segment, SegmentKind};
use crate::platform::ANGLE;
use crate::values::Ink;

const WIDTH: f32 = 284.0;

fn place(theme: &Theme, app: &App) -> Element<Msg> {
    let known = |field: Field| app.field(field);
    let angle = known(Field::Angle).map(|angle| number_field(Field::Angle, ANGLE, "Angle in degrees", Some(angle)));
    let corner = known(Field::Corner).map(|corner| number_field(Field::Corner, "R", "Corner radius", Some(corner)));
    let opacity = number_field(Field::Opacity, "%", "Opacity in percent", known(Field::Opacity));
    let kind = match app.editor.selection() {
        [only] => app.scene.item(*only).map_or("Shape", |item| item.kind.name()).to_owned(),
        several => format!("{} things", several.len()),
    };
    let last = match (angle, corner) {
        (Some(angle), corner) => {
            vec![Some(pair(angle, Some(opacity))), corner.map(|corner| pair(corner, None))]
        }
        (None, _) => vec![Some(pair(opacity, None))],
    };
    section(theme, &kind)
        .child(pair(
            number_field(Field::Left, "X", "Left edge", known(Field::Left)),
            Some(number_field(Field::Top, "Y", "Top edge", known(Field::Top))),
        ))
        .child(pair(
            number_field(Field::Width, "W", "Width", known(Field::Width)),
            Some(number_field(Field::Height, "H", "Height", known(Field::Height))),
        ))
        .children(last.into_iter().flatten())
}

fn stops(theme: &Theme, app: &App, channel: Channel, gradient: &Gradient) -> Vec<Element<Msg>> {
    let many = gradient.stops.len() > 2;
    let stop = |(index, stop): (usize, &Stop)| {
        let name = format!("Colour {} of the gradient", index + 1);
        let nudge = |by: f64| Msg::MoveStop { channel, stop: index, offset: stop.offset + by };
        let remove = many.then_some(Msg::RemoveStop(channel, index));
        let part = |what: &str| format!("{what} colour {}", index + 1);
        row()
            .width(Length::Fill(1.0))
            .gap(6)
            .align(Align::Center)
            .child(well(theme, app, channel, Some(index), stop.ink, &name))
            .child(small(theme, stop.ink.hex(), theme.text))
            .child(spacer())
            .child(icon_button(theme, Icon::Minus, &part("Move back"), false, Some(nudge(-0.05))))
            .child(small(theme, format!("{}%", (stop.offset * 100.0).round()), theme.text).min_width(34))
            .child(icon_button(theme, Icon::Plus, &part("Move on"), false, Some(nudge(0.05))))
            .child(icon_button(theme, Icon::Cross, &part("Remove"), false, remove))
    };
    gradient.stops.iter().enumerate().map(stop).collect()
}

fn coat(theme: &Theme, app: &App, channel: Channel) -> Element<Msg> {
    let title = if channel == Channel::Fill { "Fill" } else { "Outline" };
    let now = app.coat(channel).unwrap_or(Coat::Bare);
    let last = match &now {
        Coat::Solid(ink) => *ink,
        Coat::Gradient(gradient) => gradient.stops.first().map_or(Ink::BLACK, |stop| stop.ink),
        _ => Ink::BLACK,
    };
    let kinds = vec![
        ("None".to_owned(), Msg::Paint(channel, Coat::Bare)),
        ("Solid".to_owned(), Msg::Paint(channel, Coat::Solid(last))),
        ("Linear".to_owned(), Msg::SwitchGradient { channel, radial: false }),
        ("Radial".to_owned(), Msg::SwitchGradient { channel, radial: true }),
    ];
    let chosen = match &now {
        Coat::Bare => Some(0),
        Coat::Solid(_) => Some(1),
        Coat::Gradient(gradient) => Some(if gradient.is_radial() { 3 } else { 2 }),
        Coat::Other(_) => None,
    };
    let part = section(theme, title).child(choices(theme, title, kinds, chosen));
    match &now {
        Coat::Bare => part,
        Coat::Solid(ink) => part.child(
            row()
                .gap(8)
                .align(Align::Center)
                .child(well(theme, app, channel, None, *ink, &format!("{title} colour")))
                .child(small(theme, ink.hex(), theme.text))
                .child(
                    (ink.alpha < 1.0).then(|| small(theme, format!("{}%", (ink.alpha * 100.0).round()), theme.muted)),
                ),
        ),
        Coat::Gradient(gradient) => {
            let aim =
                (app.aimed().is_some_and(|aimed| aimed.channel == channel) && app.tool != Tool::Gradient).then(|| {
                    button(theme, "Aim on canvas", Tone::Plain).pad_xy(10, 0).on_press(Msg::PickTool(Tool::Gradient))
                });
            let angle = app.field(Field::Sweep(channel));
            let angle = angle.map(|angle| number_field(Field::Sweep(channel), ANGLE, "Gradient angle", Some(angle)));
            part.child(gradient_bar(gradient))
                .children(stops(theme, app, channel, gradient))
                .child(
                    row()
                        .width(Length::Fill(1.0))
                        .gap(8)
                        .child(button(theme, "Add colour", Tone::Plain).pad_xy(10, 0).on_press(Msg::AddStop(channel)))
                        .child(aim),
                )
                .child(angle.map(|angle| pair(angle, None)))
        }
        Coat::Other(value) => {
            part.child(small(theme, format!("Uses {value}, which can't be edited here"), theme.muted))
        }
    }
}

fn cap_name(cap: Cap) -> &'static str {
    match cap {
        Cap::Butt => "Flat",
        Cap::Round => "Round",
        Cap::Square => "Square",
    }
}

fn join_name(join: Join) -> &'static str {
    match join {
        Join::Miter => "Sharp",
        Join::Round => "Round",
        Join::Bevel => "Cut",
    }
}

fn labelled(theme: &Theme, name: &str, options: Vec<(String, Msg)>, chosen: Option<usize>) -> Element<Msg> {
    row()
        .width(Length::Fill(1.0))
        .gap(6)
        .align(Align::Center)
        .child(small(theme, name, theme.muted).width(46).decorative())
        .child(choices(theme, name, options, chosen).expand(1))
}

fn outline(theme: &Theme, app: &App) -> Element<Msg> {
    let part = coat(theme, app, Channel::Stroke);
    if app.coat(Channel::Stroke).is_none_or(|coat| coat == Coat::Bare) {
        return part;
    }
    let part =
        part.child(pair(number_field(Field::StrokeWidth, "↔", "Outline width", app.field(Field::StrokeWidth)), None));
    if app.editor.selection().is_empty() {
        return part;
    }
    let caps = Cap::ALL.iter().enumerate().map(|(index, cap)| (cap_name(*cap).to_owned(), Msg::SetCap(index)));
    let joins = Join::ALL.iter().enumerate().map(|(index, join)| (join_name(*join).to_owned(), Msg::SetJoin(index)));
    let dashes = DASHES.iter().enumerate().map(|(index, (name, _))| ((*name).to_owned(), Msg::SetDashes(index)));
    part.child(labelled(theme, "Dashes", dashes.collect(), app.dashes()))
        .child(labelled(theme, "Ends", caps.collect(), app.cap()))
        .child(labelled(theme, "Corners", joins.collect(), app.join()))
}

fn commands(theme: &Theme, app: &App, listed: &[Command]) -> Element<Msg> {
    let closed = app.edited_points().is_some_and(|edited| edited.points.is_closed());
    let command = |command: &Command| {
        let label = match command {
            Command::DeletePoints => "Delete",
            Command::ToggleClosed if closed => "Open path",
            Command::ToggleClosed => "Close path",
            _ => command.label(),
        };
        let face = button(theme, label, Tone::Plain).pad_xy(4, 0).expand(1).key(format!("do-{command:?}"));
        if app.can(*command) { face.on_press(Msg::Do(*command)) } else { face.disabled(true) }
    };
    row().width(Length::Fill(1.0)).gap(6).children(listed.iter().map(command))
}

fn points(theme: &Theme, app: &App) -> Element<Msg> {
    let part = section(theme, "Points");
    let Some(edited) = app.edited_points() else {
        let shape = app.can(Command::ConvertToPath);
        let words = if shape { "Turn this shape into a path to edit its points." } else { "Click a path or polygon." };
        return part
            .child(small(theme, words, theme.muted).width(Length::Fill(1.0)))
            .child(shape.then(|| commands(theme, app, &[Command::ConvertToPath])));
    };
    let segment = app.nodes.segment.and_then(|segment| edited.points.segments.get(segment));
    let chosen = segment.map(|segment| match segment {
        Segment::Arc { .. } => 2,
        Segment::Quad { .. } | Segment::Cubic { .. } => 1,
        _ => 0,
    });
    let kinds = [SegmentKind::Line, SegmentKind::Curve, SegmentKind::Arc].map(Command::Segment);
    let kinds = kinds.map(|command| (command.label().to_owned(), Msg::Do(command))).to_vec();
    let point = app.field(Field::PointX).map(|x| {
        pair(
            number_field(Field::PointX, "X", "Point, across", Some(x)),
            Some(number_field(Field::PointY, "Y", "Point, down", app.field(Field::PointY))),
        )
    });
    let arc = app.field(Field::ArcWide).map(|wide| {
        column()
            .gap(8)
            .width(Length::Fill(1.0))
            .child(pair(
                number_field(Field::ArcWide, "Rx", "Arc radius, across", Some(wide)),
                Some(number_field(Field::ArcTall, "Ry", "Arc radius, down", app.field(Field::ArcTall))),
            ))
            .child(pair(number_field(Field::ArcTilt, ANGLE, "Arc tilt", app.field(Field::ArcTilt)), None))
    });
    let hint = (chosen.is_none() && app.nodes.chosen.is_empty())
        .then(|| small(theme, "Click a point or an edge to change it.", theme.muted));
    part.child(hint)
        .child(point)
        .child(
            (!app.nodes.chosen.is_empty())
                .then(|| commands(theme, app, &[Command::SmoothPoints, Command::SharpenPoints, Command::DeletePoints])),
        )
        .child(chosen.map(|chosen| labelled(theme, "Edge", kinds, Some(chosen))))
        .child(arc)
        .child(commands(theme, app, &[Command::ToggleClosed]))
}

fn new_shapes(theme: &Theme, app: &App) -> Element<Msg> {
    let part = section(theme, if app.tool.draws() { app.tool.name() } else { "New shapes" });
    match app.tool {
        Tool::Polygon => part.child(pair(number_field(Field::Sides, "#", "Sides", app.field(Field::Sides)), None)),
        Tool::Star => part.child(pair(
            number_field(Field::Tips, "#", "Points of the star", app.field(Field::Tips)),
            Some(number_field(Field::Inner, "%", "Inner radius in percent", app.field(Field::Inner))),
        )),
        _ => part.child(small(theme, "What you draw next will look like this.", theme.muted)),
    }
}

fn about(theme: &Theme, app: &App) -> Option<Element<Msg>> {
    let [only] = app.editor.selection() else { return None };
    let kind = app.scene.item(*only).map_or("Shape", |item| item.kind.name());
    let known = |words: Words| app.words(words).unwrap_or_default();
    Some(
        section(theme, "About")
            .key(format!("about-{}", only.0))
            .child(words_field(Words::Name, "Name", kind, known(Words::Name)))
            .child(words_field(Words::Description, "Describe", "For screen readers", known(Words::Description)))
            .child(words_field(Words::Id, "Id", "None", known(Words::Id))),
    )
}

fn masking(theme: &Theme, app: &App) -> Option<Element<Msg>> {
    if app.can(Command::ReleaseMask) {
        return Some(section(theme, "Mask").child(commands(theme, app, &[Command::ReleaseMask])));
    }
    app.can(Command::Mask).then(|| {
        section(theme, "Several things")
            .child(commands(theme, app, &[Command::Mask]))
            .child(commands(theme, app, &[Command::Clip]))
            .child(commands(theme, app, &[Command::Group]))
    })
}

pub fn side(theme: &Theme, app: &App) -> Element<Msg> {
    let any = !app.editor.selection().is_empty();
    let mut parts: Vec<Element<Msg>> = Vec::new();
    if any && !app.tool.draws() {
        parts.push(place(theme, app));
        if app.tool == Tool::Nodes {
            parts.push(points(theme, app));
        }
        parts.extend(masking(theme, app));
    } else {
        parts.push(new_shapes(theme, app));
    }
    parts.push(coat(theme, app, Channel::Fill));
    parts.push(outline(theme, app));
    parts.extend(about(theme, app));
    let mut properties = scroll().key("properties").width(Length::Fill(1.0)).expand(5).min_height(120);
    for part in parts {
        properties = properties.child(part).child(divider(theme));
    }
    column().width(WIDTH).height(Length::Fill(1.0)).shrink(0).child(properties).child(layers(theme, app))
}
