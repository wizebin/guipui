use std::sync::Arc;

use guipui::access::Role;
use guipui::animation::{Animated, Feel};
use guipui::component::Cx;
use guipui::element::{Element, column, row, text};
use guipui::geometry::{Insets, Point};
use guipui::paint::{Paint, Pose, Transform};
use guipui::platform::Cursor;
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::divider;
use guipui_widgets::theme::{Theme, theme};

use crate::kit::look::{card, ring_ready};
use guipui_widgets::icons::{Icon, icon};

const FADE: f32 = 0.18;

fn heading<M: Clone>(theme: &Theme, title: &str, turn: Animated) -> Element<M> {
    let theme = *theme;
    let lit = theme.accent.with_alpha(0.1);
    let arrow = icon(Icon::Down, 16.0, theme.muted)
        .motion(turn.motion(|open| Transform { rotate: open * std::f32::consts::PI, ..Transform::default() }));
    row()
        .pad_xy(14, 11)
        .gap(10)
        .align(Align::Center)
        .paint(ring_ready(&theme, theme.radius))
        .hovered(|paint| Paint { background: Some(lit), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .role(Role::Button)
        .child(text(title).font_size(theme.text_size).weight(600).color(theme.text).expand(1))
        .child(arrow)
}

fn fading_in<M: Clone>(body: Element<M>) -> Element<M> {
    column().padding(Insets { top: 2.0, right: 14.0, bottom: 14.0, left: 14.0 }).child(body).motion(|input| {
        let along = (input.age / FADE).min(1.0);
        let translate = Point::new(0.0, (along - 1.0) * 6.0);
        Pose { transform: Transform { translate, opacity: along, ..Transform::default() }, settled: along >= 1.0 }
    })
}

#[component]
pub fn accordion<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    titles: Vec<Arc<str>>,
    many: bool,
    opened: Vec<usize>,
    children: Vec<Element<M>>,
) -> Element<M> {
    let theme = theme(cx);
    let open = cx.state("open", || opened);
    let turns = cx.animated_many("turns", titles.len(), |_| 0.0);
    let mut holder = column().key(name).paint(card(&theme)).pad(2);
    for (place, ((title, body), turn)) in titles.iter().zip(children).zip(turns).enumerate() {
        let showing = open.get().contains(&place);
        turn.aim(if showing { 1.0 } else { 0.0 }, Feel::SMOOTH);
        let toggle = open.update(move |open| match open.iter().position(|other| *other == place) {
            Some(at) => drop(open.remove(at)),
            None if many => open.push(place),
            None => *open = vec![place],
        });
        holder = holder
            .child((place > 0).then(|| divider(&theme)))
            .child(heading(&theme, title, turn).key(format!("{name}-{place}")).expanded(showing).on_press(toggle))
            .child(showing.then(|| fading_in(body).key(format!("{name}-body-{place}"))));
    }
    holder
}
