use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, row, spacer, text};
use guipui::geometry::Insets;
use guipui::paint::{Border, Color, Paint, Sides, Transform};
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button, divider};
use guipui_widgets::theme::{Theme, theme};

use crate::kit::look::card;
use guipui_widgets::icons::{Icon, icon};

fn mark<M: Clone>(theme: &Theme, place: usize, step: usize) -> Element<M> {
    let (face, ink) = if place <= step { (theme.accent, theme.on_accent) } else { (theme.background, theme.muted) };
    let edge = if place <= step { theme.accent } else { theme.line };
    let border = Border { width: 1.5, colors: Sides::all(edge) };
    let inside = match place < step {
        true => icon(Icon::Check, 14.0, ink),
        false => text((place + 1).to_string()).font_size(theme.text_size - 2.0).weight(600).color(ink),
    };
    row()
        .size(26, 26)
        .shrink(0)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(Paint { background: Some(face), border: Some(border), radius: 13.0, ..Paint::default() })
        .transition(theme.ease)
        .child(inside)
}

fn trail<M: Clone>(theme: &Theme, titles: &[Arc<str>], step: usize) -> Element<M> {
    let line = |shown: bool, reached: bool| {
        let color = match (shown, reached) {
            (false, _) => Color::TRANSPARENT,
            (true, true) => theme.accent,
            (true, false) => theme.line,
        };
        row().expand(1).height(2).background(color).transition(theme.ease)
    };
    let stop = |(place, title): (usize, &Arc<str>)| {
        let here = place == step;
        column()
            .expand(1)
            .gap(6)
            .align(Align::Center)
            .role(Role::ListItem)
            .label(format!("Step {} of {}, {title}", place + 1, titles.len()))
            .selected(here)
            .child(
                row()
                    .width(Length::Fill(1.0))
                    .align(Align::Center)
                    .child(line(place > 0, place <= step))
                    .child(mark(theme, place, step))
                    .child(line(place + 1 < titles.len(), place < step)),
            )
            .child(text(title.to_string()).font_size(theme.text_size - 2.0).weight(500).color(if here {
                theme.text
            } else {
                theme.muted
            }))
    };
    row().role(Role::List).children(titles.iter().enumerate().map(stop))
}

#[component]
pub fn wizard<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    titles: Vec<Arc<str>>,
    step: usize,
    #[prop(default = true)] ready: bool,
    #[prop(default = "Finish".into())] finish: Arc<str>,
    #[prop(default = Callback::Nothing)] on_step: Callback<usize, M>,
    #[prop(default = Callback::Nothing)] on_finish: Callback<(), M>,
    children: Vec<Element<M>>,
) -> Element<M> {
    let theme = theme(cx);
    let last = step + 1 >= titles.len();
    let back = button(&theme, "Back", Tone::Plain).key(format!("{name}-back"));
    let next = button(&theme, if last { &*finish } else { "Next" }, Tone::Primary).key(format!("{name}-next"));
    let next = match (ready, last) {
        (false, _) => next.focusable(false).transform(faded()).label("Next, not ready yet"),
        (true, true) => next.on_press(on_finish.call(())),
        (true, false) => next.on_press(on_step.call(step + 1)),
    };
    column()
        .key(name)
        .paint(card(&theme))
        .role(Role::Group)
        .child(column().pad(18).child(trail(&theme, &titles, step)))
        .child(divider(&theme))
        .child(column().key(format!("{name}-step-{step}")).pad(18).gap(12).min_height(150).children(children))
        .child(divider(&theme))
        .child(
            row()
                .padding(Insets::symmetric(18.0, 12.0))
                .child((step > 0).then(|| back.on_press(on_step.call(step.saturating_sub(1)))))
                .child(spacer())
                .child(next),
        )
}

fn faded() -> Transform {
    Transform { opacity: 0.45, ..Transform::default() }
}
