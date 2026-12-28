use std::sync::Arc;

use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, column, painted, row, stack, text};
use guipui::event::{Direction, PointerEvent};
use guipui::geometry::Point;
use guipui::paint::canvas::{Painter, Path};
use guipui::paint::{Color, Paint};
use guipui::style::{Align, TextAlign};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::kit::chart::number;
use crate::kit::icon::arc;
use crate::kit::look::{ring_ready, series_color};

const THICKNESS: f32 = 26.0;
const GROWS: f32 = 4.0;
const BETWEEN: f32 = 2.0;
const TOP: f32 = -0.25;

#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub name: Arc<str>,
    pub value: f32,
}

impl Slice {
    pub fn new(name: &str, value: f32) -> Slice {
        Slice { name: name.into(), value }
    }

    fn size(&self) -> f32 {
        if self.value.is_finite() { self.value.max(0.0) } else { 0.0 }
    }
}

fn spans(slices: &[Slice]) -> Vec<(f32, f32)> {
    let total: f32 = slices.iter().map(Slice::size).sum();
    let mut start = 0.0;
    let span = |slice: &Slice| {
        let from = start;
        start += if total > 0.0 { slice.size() / total } else { 0.0 };
        (from, start)
    };
    slices.iter().map(span).collect()
}

fn slice_at(spans: &[(f32, f32)], event: &PointerEvent) -> Option<usize> {
    let middle = Point::new(event.size.width * 0.5, event.size.height * 0.5);
    let from = event.local - middle;
    if from.length() > middle.x.min(middle.y) || from.length() < middle.x.min(middle.y) - THICKNESS - GROWS * 2.0 {
        return None;
    }
    let turn = (from.y.atan2(from.x) / std::f32::consts::TAU - TOP).rem_euclid(1.0);
    spans.iter().position(|(start, end)| turn >= *start && turn < *end)
}

#[derive(Clone, PartialEq)]
struct Ring {
    spans: Vec<(f32, f32)>,
    colors: Vec<Color>,
    lit: Option<usize>,
    empty: Color,
}

fn paint_ring(painter: &mut Painter, ring: &Ring) {
    let size = painter.size();
    let middle = Point::new(size.width * 0.5, size.height * 0.5);
    let outer = size.width.min(size.height) * 0.5 - GROWS;
    let mut band = |from: f32, to: f32, outer: f32, inner: f32, color: Color| {
        let around = |radius: f32| BETWEEN * 0.5 / (std::f32::consts::TAU * radius);
        let (wide, narrow) = (around(outer), around(inner));
        if to - from <= narrow * 2.0 {
            return;
        }
        let mut outline = arc(middle, outer, TOP + from + wide, TOP + to - wide);
        outline.extend(arc(middle, inner, TOP + to - narrow, TOP + from + narrow));
        painter.fill(&Path::polygon(&outline), color);
    };
    if ring.spans.last().is_none_or(|(_, end)| *end <= 0.0) {
        band(0.0, 1.0, outer, outer - THICKNESS, ring.empty);
    }
    for (place, ((from, to), color)) in ring.spans.iter().zip(&ring.colors).enumerate() {
        let grown = if ring.lit == Some(place) { GROWS } else { 0.0 };
        band(*from, *to, outer + grown, outer - THICKNESS, *color);
    }
}

#[component]
pub fn donut<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    title: Arc<str>,
    slices: Vec<Slice>,
    unit: Arc<str>,
    #[prop(default = 190.0)] side: f32,
) -> Element<M> {
    let theme = theme(cx);
    let lit = cx.state("lit", || None::<usize>);
    let (at, light, count) = (*lit.get(), lit.setter(), slices.len());
    let total: f32 = slices.iter().map(Slice::size).sum();
    let places = spans(&slices);
    let share = |slice: &Slice| format!("{:.0}%", if total > 0.0 { slice.size() / total * 100.0 } else { 0.0 });
    let amount = |value: f32| format!("{}{unit}", number(value));
    let reading = |slice: &Slice| format!("{} {}, {}", slice.name, amount(slice.size()), share(slice));
    let (big, under) = match at.and_then(|at| slices.get(at)) {
        Some(slice) => (amount(slice.size()), format!("{}, {}", slice.name, share(slice))),
        None => (amount(total), "Total".to_owned()),
    };
    let steer = move |direction: Direction| {
        let to = match direction {
            Direction::Right => at.map_or(Some(0), |at| Some(at + 1)).filter(|to| *to < count),
            Direction::Left => at.map_or(count.checked_sub(1), |at| at.checked_sub(1)),
            _ => None,
        };
        to.map(|to| light.set(Some(to)))
    };
    let ring = Ring {
        spans: places.clone(),
        colors: (0..count).map(|place| series_color(&theme, place)).collect(),
        lit: at,
        empty: theme.line,
    };
    let word = |words: String, size: f32, ink: Color| {
        text(words).font_size(size).color(ink).text_align(TextAlign::Center).decorative()
    };
    let middle = column()
        .center_self()
        .width(side - (THICKNESS + GROWS) * 2.0 - 12.0)
        .gap(2)
        .child(word(big, 24.0, theme.text).weight(600))
        .child(word(under, theme.text_size - 2.0, theme.muted));
    let figure = stack()
        .key(format!("{name}-ring"))
        .size(side, side)
        .shrink(0)
        .paint(ring_ready(&theme, side * 0.5))
        .focused(|paint| theme.focused(paint))
        .focusable(true)
        .on_nav(steer)
        .on_move(move |event| light.set(slice_at(&places, event)))
        .on_hover(move |over| (!over).then(|| light.set(None)))
        .on_focus(move |focused| (!focused).then(|| light.set(None)))
        .role(Role::Grid)
        .label(at.and_then(|at| slices.get(at)).map_or_else(
            || format!("{title}, {} in all", amount(total)),
            |slice| format!("{title}. {}", reading(slice)),
        ))
        .child(painted(ring, paint_ring))
        .child(middle);
    let line = |(place, slice): (usize, &Slice)| {
        let glow = theme.accent.with_alpha(if at == Some(place) { 0.14 } else { 0.0 });
        let words = |words: String, ink: Color| text(words).font_size(theme.text_size - 1.0).color(ink);
        row()
            .key(format!("{name}-{place}"))
            .pad_xy(8, 5)
            .gap(10)
            .align(Align::Center)
            .paint(Paint { background: Some(glow), radius: theme.radius, ..Paint::default() })
            .on_hover(move |over| light.set(over.then_some(place)))
            .role(Role::Cell)
            .label(reading(slice))
            .child(row().size(10, 10).shrink(0).radius(3).background(series_color(&theme, place)))
            .child(words(slice.name.to_string(), theme.text).expand(1))
            .child(words(amount(slice.size()), theme.text).weight(600))
            .child(words(share(slice), theme.muted).width(38).text_align(TextAlign::End))
    };
    column()
        .key(name)
        .gap(12)
        .child(text(title.to_string()).font_size(theme.text_size + 1.0).weight(600).color(theme.text))
        .child(
            row()
                .gap(20)
                .align(Align::Center)
                .child(figure)
                .child(column().expand(1).max_width(320).children(slices.iter().enumerate().map(line))),
        )
}

#[cfg(test)]
mod tests {
    use super::{Slice, spans};

    #[test]
    fn slices_share_a_whole_turn() {
        let slices = [Slice::new("One", 1.0), Slice::new("Bad", f32::NAN), Slice::new("Three", 3.0)];
        assert_eq!(spans(&slices), [(0.0, 0.25), (0.25, 0.25), (0.25, 1.0)]);
        assert_eq!(spans(&[Slice::new("None", 0.0)]), [(0.0, 0.0)]);
    }
}
