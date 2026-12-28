use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, Setter};
use guipui::element::{Element, column, painted, row, scroll, spacer, stack, text, wrap};
use guipui::event::Direction;
use guipui::geometry::{Insets, Point, Rect};
use guipui::paint::canvas::{Painter, Path};
use guipui::paint::{Color, Paint};
use guipui::style::{Align, Float, Justify, Length, TextAlign};
use guipui_macros::component;
use guipui_widgets::controls::divider;
use guipui_widgets::theme::{Theme, theme};

use crate::kit::look::{ring_ready, series_color, shadow};
use guipui_widgets::choice::segmented;

const EDGE: f32 = 8.0;
const AXIS: f32 = 44.0;
const ENDS: f32 = 84.0;
const THICKEST: f32 = 24.0;
const BETWEEN: f32 = 2.0;
const ROUNDING: f32 = 4.0;
const CROWDED: f32 = 14.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartKind {
    #[default]
    Lines,
    Areas,
    Bars,
    Stacked,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: Arc<str>,
    pub values: Arc<[f32]>,
}

impl Series {
    pub fn new(name: &str, values: &[f32]) -> Series {
        Series { name: name.into(), values: values.into() }
    }

    fn at(&self, place: usize) -> f32 {
        self.values.get(place).copied().filter(|value| value.is_finite()).unwrap_or(0.0).max(0.0)
    }
}

pub fn ticks(most: f32) -> Vec<f32> {
    if !most.is_finite() || most <= 0.0 {
        return vec![0.0, 1.0];
    }
    let rough = most / 4.0;
    let power = 10f32.powf(rough.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].map(|step| step * power).into_iter().find(|step| *step >= rough * 0.999);
    let step = step.unwrap_or(rough);
    let count = (most / step - 1.0e-3).ceil().max(1.0) as usize;
    (0..=count).map(|place| place as f32 * step).collect()
}

pub fn number(value: f32) -> String {
    let trimmed = |value: f32, unit: &str| {
        let words = format!("{value:.1}");
        format!("{}{unit}", words.strip_suffix(".0").unwrap_or(&words))
    };
    match value.abs() {
        size if size >= 1.0e6 => trimmed(value / 1.0e6, "M"),
        size if size >= 1.0e4 => trimmed(value / 1.0e3, "K"),
        size if size >= 1.0e3 => {
            let whole = value.round() as i64;
            format!("{},{:03}", whole / 1000, (whole % 1000).abs())
        }
        _ => trimmed(value, ""),
    }
}

#[derive(Clone, PartialEq)]
struct Plot {
    kind: ChartKind,
    series: Vec<Series>,
    count: usize,
    lines: usize,
    top: f32,
    lit: Option<usize>,
    colors: Vec<Color>,
    surface: Color,
    grid: Color,
    axis: Color,
}

impl Plot {
    fn rise(&self, value: f32, height: f32) -> f32 {
        height - EDGE - (height - EDGE * 2.0) * (value / self.top)
    }
}

fn column_shape(bar: Rect, rounded: bool) -> Path {
    let radius = if rounded { ROUNDING.min(bar.height).min(bar.width * 0.5) } else { 0.0 };
    let mut path = Path::new();
    path.move_to(Point::new(bar.x, bar.bottom()));
    path.line_to(Point::new(bar.x, bar.y + radius));
    path.quad_to(Point::new(bar.x, bar.y), Point::new(bar.x + radius, bar.y));
    path.line_to(Point::new(bar.right() - radius, bar.y));
    path.quad_to(Point::new(bar.right(), bar.y), Point::new(bar.right(), bar.y + radius));
    path.line_to(Point::new(bar.right(), bar.bottom()));
    path.close();
    path
}

fn paint_lines(painter: &mut Painter, plot: &Plot, slot: f32, height: f32) {
    let places = |series: &Series| -> Vec<Point> {
        let point = |place: usize| Point::new((place as f32 + 0.5) * slot, plot.rise(series.at(place), height));
        (0..plot.count).map(point).collect()
    };
    if plot.kind == ChartKind::Areas {
        for (series, color) in plot.series.iter().zip(&plot.colors) {
            let mut outline = places(series);
            let ends = outline.first().zip(outline.last()).map(|(first, last)| (first.x, last.x));
            let Some((left, right)) = ends else { continue };
            outline.extend([Point::new(right, height - EDGE), Point::new(left, height - EDGE)]);
            painter.fill(&Path::polygon(&outline), color.with_alpha(0.12));
        }
    }
    if let Some(lit) = plot.lit {
        let x = (lit as f32 + 0.5) * slot;
        painter.line(Point::new(x, EDGE), Point::new(x, height - EDGE), 1.0, plot.axis);
    }
    for (series, color) in plot.series.iter().zip(&plot.colors) {
        let points = places(series);
        let mut path = Path::new();
        for (place, point) in points.iter().enumerate() {
            if place == 0 { path.move_to(*point) } else { path.line_to(*point) }
        }
        painter.stroke(&path, 2.0, *color);
        for point in points.last().into_iter().chain(plot.lit.and_then(|lit| points.get(lit))) {
            painter.circle(*point, 6.0, plot.surface);
            painter.circle(*point, 4.0, *color);
        }
    }
}

fn paint_bars(painter: &mut Painter, plot: &Plot, slot: f32, height: f32) {
    let stacked = plot.kind == ChartKind::Stacked;
    let beside = if stacked { 1 } else { plot.series.len().max(1) } as f32;
    let wide = ((slot * 0.7 - BETWEEN * (beside - 1.0)) / beside).clamp(1.0, THICKEST);
    let start = (slot - wide * beside - BETWEEN * (beside - 1.0)) * 0.5;
    for place in 0..plot.count {
        let faint = plot.lit.is_some_and(|lit| lit != place);
        let left = place as f32 * slot + start;
        let topmost = plot.series.iter().rposition(|series| series.at(place) > 0.0);
        let mut below = 0.0;
        for (order, (series, color)) in plot.series.iter().zip(&plot.colors).enumerate() {
            let value = series.at(place);
            if value <= 0.0 {
                continue;
            }
            let (x, base) = if stacked { (left, below) } else { (left + order as f32 * (wide + BETWEEN), 0.0) };
            let (bottom, top) = (plot.rise(base, height), plot.rise(base + value, height));
            let gap = if base > 0.0 { BETWEEN } else { 0.0 };
            let bar = Rect::new(x, top, wide, (bottom - top - gap).max(1.0));
            let ink = if faint { color.mix(plot.surface, 0.55) } else { *color };
            painter.fill(&column_shape(bar, !stacked || topmost == Some(order)), ink);
            below += value;
        }
    }
}

fn paint_plot(painter: &mut Painter, plot: &Plot) {
    let size = painter.size();
    for line in 0..plot.lines {
        let y = plot.rise(plot.top * line as f32 / (plot.lines - 1).max(1) as f32, size.height);
        let color = if line == 0 { plot.axis } else { plot.grid };
        painter.line(Point::new(0.0, y), Point::new(size.width, y), 1.0, color);
    }
    let slot = size.width / plot.count.max(1) as f32;
    match plot.kind {
        ChartKind::Lines | ChartKind::Areas => paint_lines(painter, plot, slot, size.height),
        ChartKind::Bars | ChartKind::Stacked => paint_bars(painter, plot, slot, size.height),
    }
}

fn small<M>(theme: &Theme, words: impl Into<String>) -> Element<M> {
    text(words).font_size(theme.text_size - 2.0).color(theme.muted)
}

fn key_mark<M>(kind: ChartKind, color: Color) -> Element<M> {
    let tall = if matches!(kind, ChartKind::Lines | ChartKind::Areas) { 3 } else { 10 };
    row().size(12, tall).shrink(0).radius(if tall == 3 { 1.5 } else { 3.0 }).background(color)
}

pub fn chart_tooltip<M>(theme: &Theme, title: &str, rows: Vec<(Element<M>, String, String)>) -> Element<M> {
    let (color, offset, blur) = shadow(theme);
    let line = |(mark, value, name): (Element<M>, String, String)| {
        row()
            .gap(8)
            .align(Align::Center)
            .child(mark)
            .child(text(value).font_size(theme.text_size).weight(600).color(theme.text))
            .child(small(theme, name))
    };
    column()
        .key("chart-tooltip")
        .pad_xy(12, 9)
        .gap(4)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(color, offset, blur)
        .decorative()
        .child(small(theme, title))
        .children(rows.into_iter().map(line))
}

fn table<M>(theme: &Theme, labels: &[Arc<str>], series: &[Series], unit: &str, height: f32) -> Element<M> {
    let cell = |words: String, strong: bool, end: bool| {
        text(words)
            .expand(1)
            .font_size(theme.text_size - 1.0)
            .weight(if strong { 600 } else { 400 })
            .color(theme.text)
            .text_align(if end { TextAlign::End } else { TextAlign::Start })
    };
    let heads = series.iter().map(|series| cell(series.name.to_string(), true, true).role(Role::ColumnHeader));
    let head = row().pad_xy(8, 7).gap(12).role(Role::Row).child(cell(String::new(), true, false)).children(heads);
    let line = |(place, label): (usize, &Arc<str>)| {
        let values = series.iter().map(|series| {
            let value = format!("{}{unit}", number(series.at(place)));
            cell(value, false, true).role(Role::Cell)
        });
        let line = row().pad_xy(8, 6).gap(12).role(Role::Row);
        column()
            .child(divider(theme))
            .child(line.child(cell(label.to_string(), false, false).role(Role::RowHeader)).children(values))
    };
    scroll()
        .key("chart-table")
        .height(height)
        .focusable(true)
        .paint(ring_ready(theme, theme.radius))
        .focused(|paint| theme.focused(paint))
        .role(Role::Grid)
        .child(head)
        .children(labels.iter().enumerate().map(line))
}

fn end_names<M>(theme: &Theme, plot: &Plot, height: f32) -> Option<Element<M>> {
    let last = plot.count.checked_sub(1)?;
    let heights: Vec<f32> = plot.series.iter().map(|series| plot.rise(series.at(last), height)).collect();
    let mut sorted = heights.clone();
    sorted.sort_by(f32::total_cmp);
    if sorted.windows(2).any(|pair| pair[1] - pair[0] < CROWDED) {
        return None;
    }
    let names = plot.series.iter().zip(heights).map(|(series, y)| {
        small(theme, series.name.to_string())
            .absolute()
            .width(ENDS)
            .margin(Insets { top: y - EDGE, left: 2.0, ..Insets::ZERO })
            .truncate()
    });
    Some(stack().width(ENDS).shrink(0).height(height).decorative().children(names))
}

fn slot<M: Clone + Send + Sync + 'static>(
    key: String,
    place: usize,
    words: String,
    light: Setter<Option<usize>>,
    tip: Option<Element<M>>,
) -> Element<M> {
    column()
        .key(key)
        .expand(1)
        .height(Length::Fill(1.0))
        .on_hover(move |over| {
            light.update(move |lit| match over {
                true => *lit = Some(place),
                false => *lit = lit.filter(|other| *other != place),
            })
        })
        .role(Role::Cell)
        .label(words)
        .child(tip.map(|tip| tip.float(Float::right().align(Align::Center).gap(4))))
}

/// Lines, areas, bars or stacked bars over one axis that starts from nothing, so no value may be below zero.
/// Pointing at a place, or steering to it with left and right, shows every series there. The same numbers are a table
/// at the press of a button.
#[component]
pub fn chart<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    title: Arc<str>,
    kind: ChartKind,
    labels: Vec<Arc<str>>,
    series: Vec<Series>,
    unit: Arc<str>,
    #[prop(default = 220.0)] height: f32,
    #[prop(default = 1)] label_every: usize,
) -> Element<M> {
    let theme = theme(cx);
    let lit = cx.state("lit", || None::<usize>);
    let as_table = cx.state("table", || 0usize);
    let (at, light, count) = (*lit.get(), lit.setter(), labels.len());
    let stacked = |place: usize| series.iter().map(|series| series.at(place)).sum::<f32>();
    let tallest = |place: usize| series.iter().map(|series| series.at(place)).fold(0.0, f32::max);
    let most = (0..count).map(|place| if kind == ChartKind::Stacked { stacked(place) } else { tallest(place) });
    let marks = ticks(most.fold(0.0, f32::max));
    let plot = Plot {
        kind,
        count,
        lines: marks.len(),
        top: marks.last().copied().unwrap_or(1.0),
        lit: at,
        colors: (0..series.len()).map(|place| series_color(&theme, place)).collect(),
        surface: theme.surface,
        grid: theme.line.mix(theme.surface, if theme.is_dark() { 0.35 } else { 0.4 }),
        axis: theme.muted.mix(theme.surface, 0.4),
        series: series.clone(),
    };
    let reading = |place: usize| {
        let values = series.iter().map(|series| format!("{} {}{unit}", series.name, number(series.at(place))));
        format!("{}: {}", labels[place], values.collect::<Vec<_>>().join(", "))
    };
    let tooltip = |place: usize| {
        let rows = series.iter().zip(&plot.colors).map(|(series, color)| {
            (key_mark(ChartKind::Lines, *color), format!("{}{unit}", number(series.at(place))), series.name.to_string())
        });
        chart_tooltip(&theme, &labels[place], rows.collect())
    };
    let slots = (0..count).map(|place| {
        let tip = (at == Some(place)).then(|| tooltip(place));
        slot(format!("{name}-{place}"), place, reading(place), light, tip)
    });
    let steer = move |direction: Direction| {
        let to = match (direction, at) {
            (Direction::Left, Some(at)) => at.checked_sub(1),
            (Direction::Right, Some(at)) => Some(at + 1).filter(|to| *to < count),
            (Direction::Left, None) => count.checked_sub(1),
            (Direction::Right, None) => (count > 0).then_some(0),
            _ => None,
        };
        to.map(|to| light.set(Some(to)))
    };
    let ends = matches!(kind, ChartKind::Lines | ChartKind::Areas)
        .then(|| end_names(&theme, &plot, height).filter(|_| series.len() > 1))
        .flatten();
    let gutter = ends.is_some();
    let figure = stack()
        .key(format!("{name}-plot"))
        .expand(1)
        .height(height)
        .paint(ring_ready(&theme, 4.0))
        .focused(|paint| Paint { border: theme.focused(paint).border, ..paint })
        .focusable(true)
        .on_nav(steer)
        .on_focus(move |focused| (!focused).then(|| light.set(None)))
        .role(Role::Grid)
        .label(at.map_or_else(|| title.to_string(), |place| format!("{title}. {}", reading(place))))
        .child(painted(plot.clone(), paint_plot))
        .child(row().children(slots));
    let axis_label =
        |mark: &f32| small(&theme, format!("{}{unit}", number(*mark))).height(EDGE * 2.0).text_align(TextAlign::End);
    let scale = column()
        .width(AXIS)
        .shrink(0)
        .height(height)
        .padding(Insets { right: 8.0, ..Insets::ZERO })
        .justify(Justify::SpaceBetween)
        .decorative()
        .children(marks.iter().rev().map(axis_label));
    let bottom = labels.iter().enumerate().map(|(place, label)| {
        let shown = place % label_every.max(1) == 0;
        row().expand(1).justify(Justify::Center).child(shown.then(|| small(&theme, label.to_string()).shrink(0)))
    });
    let right = if gutter { ENDS } else { 0.0 };
    let chart = column()
        .gap(4)
        .child(row().child(scale).child(figure).child(ends))
        .child(row().padding(Insets { left: AXIS, right, ..Insets::ZERO }).decorative().children(bottom));
    let legend = series.iter().enumerate().map(|(place, series)| {
        let mark = key_mark(kind, series_color(&theme, place));
        row().gap(6).align(Align::Center).child(mark).child(small(&theme, series.name.to_string()))
    });
    let legend = wrap().gap(14).expand(1).children((series.len() > 1).then_some(legend).into_iter().flatten());
    let choice: Callback<usize, M> = as_table.setter().into();
    column()
        .key(name)
        .gap(12)
        .child(
            row()
                .align(Align::Center)
                .gap(12)
                .child(text(title.to_string()).font_size(theme.text_size + 1.0).weight(600).color(theme.text))
                .child(spacer())
                .child(segmented(&theme, &format!("{name}-view"), &["Chart", "Table"], *as_table.get(), choice)),
        )
        .child((series.len() > 1).then_some(row().child(legend)))
        .child(match *as_table.get() {
            0 => chart,
            _ => table(&theme, &labels, &series, &unit, height + EDGE * 2.0 + 4.0),
        })
}

#[cfg(test)]
mod tests {
    use super::{Series, number, ticks};

    #[test]
    fn ticks_are_round_and_reach_the_top() {
        assert_eq!(ticks(87.0), [0.0, 25.0, 50.0, 75.0, 100.0]);
        assert_eq!(ticks(100.0), [0.0, 25.0, 50.0, 75.0, 100.0]);
        for most in [0.03, 0.7, 3.0, 11.0, 999.0, 1234.0, 5.0e6] {
            let marks = ticks(most);
            assert!(*marks.last().unwrap() >= most * 0.998 && marks.len() <= 7, "{most}: {marks:?}");
        }
        for odd in [0.0, -4.0, f32::NAN, f32::INFINITY] {
            assert_eq!(ticks(odd), [0.0, 1.0]);
        }
    }

    #[test]
    fn numbers_stay_short() {
        let shown = [0.0, 2.5, 940.0, 1284.0, 12_900.0, 4_200_000.0].map(number);
        assert_eq!(shown, ["0", "2.5", "940", "1,284", "12.9K", "4.2M"]);
    }

    #[test]
    fn missing_and_impossible_values_count_as_none() {
        let series = Series::new("Odd", &[f32::NAN, -3.0, 4.0]);
        assert_eq!([0, 1, 2, 3].map(|place| series.at(place)), [0.0, 0.0, 4.0, 0.0]);
    }
}
