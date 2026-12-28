//! Lines over an axis, with the values under the pointer.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Cx, Function, component};
use guipui::element::{Element, column, painted, row, stack, text, wrap};
use guipui::event::{Direction, PointerEvent};
use guipui::geometry::{Insets, Point, Size};
use guipui::paint::Color;
use guipui::paint::canvas::{Painter, Path};
use guipui::style::{Align, Float, Justify, Length, TextAlign};
use guipui::ui::layout::Place;

use crate::table::{Cells, Column, Selects, TableProps, table};
use crate::theme::{Theme, theme};

/// Room above and below the lines, for half a mark.
const EDGE: f64 = 6.0;
const WIDTH: f32 = 2.0;
const DOT: f32 = 4.0;
/// About how far apart the lines across are.
const APART: f64 = 46.0;
/// What each name along the bottom has.
const ROOM: f32 = 110.0;
/// How many there are of those until it's known how wide it is.
const NAMES: f64 = 6.0;
const LETTER: f32 = 0.6;

/// How far across each is and its value, from left to right.
pub type Points = Arc<[(f64, f64)]>;

/// One line. A point with a value that isn't a number is a gap.
#[derive(Clone, Debug)]
pub struct Line {
    pub name: Arc<str>,
    pub points: Points,
    /// One of the theme's for lines, by its place, unless there's one it always has.
    pub color: Option<Color>,
}

/// By their bits, as a gap is never equal to itself.
fn same(one: &Points, other: &Points) -> bool {
    let bits = |(at, value): &(f64, f64)| (at.to_bits(), value.to_bits());
    Arc::ptr_eq(one, other) || one.iter().map(bits).eq(other.iter().map(bits))
}

impl PartialEq for Line {
    fn eq(&self, other: &Line) -> bool {
        self.name == other.name && self.color == other.color && same(&self.points, &other.points)
    }
}

impl Line {
    /// `points` go from left to right, and one that's `NaN` high leaves a gap.
    pub fn new(name: impl Into<Arc<str>>, points: impl Into<Points>) -> Line {
        Line { name: name.into(), points: points.into(), color: None }
    }

    fn values(&self) -> impl Iterator<Item = f64> {
        self.points.iter().map(|(_, value)| *value).filter(|value| value.is_finite())
    }

    /// The value there, if it has one.
    fn at(&self, across: f64) -> Option<f64> {
        let place = self.points.partition_point(|(at, _)| *at < across);
        self.points.get(place).filter(|(at, value)| *at == across && value.is_finite()).map(|(_, value)| *value)
    }

    fn nearest(&self, across: f64) -> Option<f64> {
        let place = self.points.partition_point(|(at, _)| *at < across);
        let known = |place: &usize| self.points[*place].1.is_finite();
        let before = (0..place).rev().find(known);
        let after = (place..self.points.len()).find(known);
        let away = |place: usize| (self.points[place].0 - across).abs();
        let near = [before, after].into_iter().flatten().min_by(|one, other| away(*one).total_cmp(&away(*other)));
        near.map(|place| self.points[place].0)
    }
}

/// Begin with `LineChartProps::new`, and change what should be different.
#[derive(Clone, PartialEq)]
pub struct LineChartProps {
    pub name: Arc<str>,
    /// What it's called, for those who can't see it. It isn't shown.
    pub title: Arc<str>,
    pub lines: Vec<Line>,
    /// How far it goes from left to right. As far as the points do otherwise.
    pub across: Option<(f64, f64)>,
    /// How far it goes from bottom to top. From nothing to past the highest value otherwise, or from below the lowest where
    /// that's less than nothing.
    pub up: Option<(f64, f64)>,
    /// Which values have a line across, named at the side. Round ones otherwise, about 46 pixels apart.
    pub up_marks: Option<Arc<[f64]>>,
    /// A value in words, as in "12 MB".
    pub up_words: Function<f64, String>,
    /// Where along the bottom has words. At round numbers otherwise, which for times are seldom the ones people would choose.
    pub across_marks: Option<Arc<[f64]>>,
    /// Somewhere along the bottom in words, as in "3 May".
    pub across_words: Function<f64, String>,
    /// With what's written along the bottom.
    pub height: f32,
    /// Without them it's only the lines, to go in a row or a card.
    pub axes: bool,
    /// Colours in what's under each line.
    pub filled: bool,
    /// Shows the numbers in a table instead. Give people a way to it, as some of the colours are pale on white.
    pub as_table: bool,
}

impl LineChartProps {
    pub fn new(name: impl Into<Arc<str>>, title: impl Into<Arc<str>>, lines: Vec<Line>) -> LineChartProps {
        LineChartProps {
            name: name.into(),
            title: title.into(),
            lines,
            across: None,
            up: None,
            up_marks: None,
            up_words: Function::new(short),
            across_marks: None,
            across_words: Function::new(short),
            height: 220.0,
            axes: true,
            filled: false,
            as_table: false,
        }
    }
}

/// A number in few letters: 940, 1,284, 12.94K, 4.2M.
pub fn short(value: f64) -> String {
    let small = value.abs();
    if small > 0.0 && small < 1.0e-6 {
        return format!("{value:.2e}");
    }
    let trimmed = |value: f64, places: usize, unit: &str| {
        let words = format!("{value:.places$}");
        let words = if words.contains('.') { words.trim_end_matches('0').trim_end_matches('.') } else { &words };
        format!("{}{unit}", if words == "-0" { "0" } else { words })
    };
    match value.abs() {
        size if size >= 9.99995e8 => trimmed(value / 1.0e9, 2, "B"),
        size if size >= 9.99995e5 => trimmed(value / 1.0e6, 2, "M"),
        size if size >= 1.0e4 => trimmed(value / 1.0e3, 2, "K"),
        size if size >= 999.5 => {
            let whole = value.round() as i64;
            format!("{},{:03}", whole / 1000, (whole % 1000).abs())
        }
        size if size >= 10.0 => trimmed(value, 1, ""),
        size if size > 0.0 && size < 0.1 => trimmed(value, (2.0 - size.log10().floor()) as usize, ""),
        _ => trimmed(value, 3, ""),
    }
}

/// Round values from the first at or below `least` to the first at or above `most`, about `count` steps apart.
pub fn round_steps((least, most): (f64, f64), count: f64) -> Vec<f64> {
    let span = most - least;
    if !span.is_finite() || span <= 0.0 {
        return vec![least.min(most), least.min(most) + 1.0];
    }
    let rough = span / count.max(1.0);
    let power = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0].map(|step| step * power).into_iter().find(|step| *step >= rough * 0.999);
    let step = step.unwrap_or(10.0 * power);
    if !step.is_normal() {
        return vec![least, least + 1.0];
    }
    let first = (least / step + 1.0e-6).floor() as i64;
    let last = (most / step - 1.0e-6).ceil() as i64;
    (first..=last).map(|place| place as f64 * step).collect()
}

#[derive(Clone)]
struct Plot {
    lines: Vec<(Points, Color)>,
    across: (f64, f64),
    up: (f64, f64),
    marks: Vec<f64>,
    grid: Color,
    axis: Color,
    filled: Option<f32>,
}

fn share((from, to): (f64, f64), at: f64) -> f64 {
    if to > from { (at - from) / (to - from) } else { 0.5 }
}

impl PartialEq for Plot {
    fn eq(&self, other: &Plot) -> bool {
        let alike =
            |((one, color), (other, second)): (&(Points, Color), &(Points, Color))| color == second && same(one, other);
        self.lines.len() == other.lines.len()
            && self.lines.iter().zip(&other.lines).all(alike)
            && self.across == other.across
            && self.up == other.up
            && self.marks == other.marks
            && self.grid == other.grid
            && self.axis == other.axis
            && self.filled == other.filled
    }
}

impl Plot {
    fn place(&self, (at, value): (f64, f64), size: Size) -> Point {
        let (wide, tall) = (f64::from(size.width), f64::from(size.height) - EDGE * 2.0);
        let x = share(self.across, at) * wide;
        Point::new(x as f32, (EDGE + (1.0 - share(self.up, value)) * tall) as f32)
    }

    /// The parts of a line between its gaps. Where there are more points than pixels, those that stand out.
    fn runs(&self, points: &[(f64, f64)], size: Size) -> Vec<Vec<Point>> {
        let mut runs: Vec<Vec<Point>> = Vec::new();
        for run in points.split(|(_, value)| !value.is_finite()).filter(|run| !run.is_empty()) {
            let mut kept: Vec<Point> = Vec::new();
            for column in
                run.chunk_by(|one, other| self.place(*one, size).x.floor() == self.place(*other, size).x.floor())
            {
                let value = |place: &usize, other: &usize| column[*place].1.total_cmp(&column[*other].1);
                let least = (0..column.len()).min_by(value).unwrap_or(0);
                let most = (0..column.len()).max_by(value).unwrap_or(0);
                let mut places = [0, least, most, column.len() - 1];
                places.sort_unstable();
                for (order, place) in places.iter().enumerate() {
                    if order == 0 || places[order - 1] != *place {
                        kept.push(self.place(column[*place], size));
                    }
                }
            }
            runs.push(kept);
        }
        runs
    }
}

fn paint(painter: &mut Painter, plot: &Plot) {
    let size = painter.size();
    for mark in &plot.marks {
        let y = plot.place((0.0, *mark), size).y.round() + 0.5;
        let color = if *mark == 0.0 { plot.axis } else { plot.grid };
        painter.line(Point::new(0.0, y), Point::new(size.width, y), 1.0, color);
    }
    let base = plot.place((0.0, plot.up.0.max(0.0).min(plot.up.1)), size).y;
    let runs: Vec<_> = plot.lines.iter().map(|(points, color)| (plot.runs(points, size), *color)).collect();
    if let Some(wash) = plot.filled {
        for (runs, color) in &runs {
            for run in runs.iter().filter(|run| run.len() > 1) {
                let mut outline = run.clone();
                outline.extend([Point::new(run[run.len() - 1].x, base), Point::new(run[0].x, base)]);
                painter.fill(&Path::polygon(&outline), color.with_alpha(wash));
            }
        }
    }
    for (runs, color) in &runs {
        for run in runs {
            match run[..] {
                [only] => {
                    let radius = DOT * 0.75;
                    let x = only.x.min(size.width - radius).max(radius);
                    painter.circle(Point::new(x, only.y), radius, *color)
                }
                _ => painter.stroke(&Path::through(run), WIDTH, *color),
            }
        }
    }
}

fn small<M>(theme: &Theme, words: String) -> Element<M> {
    text(words).font_size(theme.text_size - 2.0).color(theme.muted)
}

fn key_mark<M>(color: Color) -> Element<M> {
    row().size(12, 3).shrink(0).radius(1.5).background(color)
}

struct Chart<'a> {
    props: &'a LineChartProps,
    theme: Theme,
    plot: Plot,
}

impl Chart<'_> {
    fn colored(&self) -> impl Iterator<Item = (&Line, Color)> {
        self.props.lines.iter().zip(self.plot.lines.iter().map(|(_, color)| *color))
    }

    fn reading(&self, across: f64) -> String {
        let read = |line: &Line| Some(format!("{} {}", line.name, self.props.up_words.call(line.at(across)?)));
        let values: Vec<String> = self.props.lines.iter().filter_map(read).collect();
        format!("{}: {}", self.props.across_words.call(across), values.join(", "))
    }

    /// What's over the lines, so that they aren't painted again as the pointer moves.
    fn pointed<M>(&self, across: f64, size: Size) -> Vec<Element<M>> {
        let theme = &self.theme;
        let at = |left: f32, top: f32| Insets { left, top, ..Insets::ZERO };
        let found: Vec<(&Line, Color, f64)> =
            self.colored().filter_map(|(line, color)| Some((line, color, line.at(across)?))).collect();
        let x = self.plot.place((across, 0.0), size).x;
        let values = found.iter().map(|(line, color, value)| {
            row()
                .gap(8)
                .align(Align::Center)
                .child(key_mark(*color))
                .child(text(self.props.up_words.call(*value)).font_size(theme.text_size).weight(600).color(theme.text))
                .child(small(theme, line.name.to_string()))
        });
        let tip = column()
            .key("tip")
            .pad_xy(12, 9)
            .gap(4)
            .paint(theme.boxed(theme.raised, theme.line))
            .soft_shadow(Color::BLACK.with_alpha(if theme.is_dark() { 0.5 } else { 0.18 }), Point::new(0.0, 6.0), 18.0)
            .decorative()
            .child(small(theme, self.props.across_words.call(across)))
            .children(values)
            .float(Float::right().align(Align::Center).gap(8));
        let line = column()
            .absolute()
            .margin(at((x - 0.5).round(), 0.0))
            .size(1, size.height)
            .background(self.plot.axis)
            .decorative()
            .child(tip);
        let dots = found.iter().map(|(_, color, value)| {
            let spot = self.plot.place((across, *value), size);
            column()
                .absolute()
                .margin(at(spot.x - DOT, spot.y - DOT))
                .size(DOT * 2.0, DOT * 2.0)
                .radius(DOT)
                .background(*color)
                .outline(2, theme.surface)
                .decorative()
        });
        [line].into_iter().chain(dots).collect()
    }

    fn legend<M>(&self) -> Element<M> {
        wrap().gap(14).children(self.colored().map(|(line, color)| {
            let name = small(&self.theme, line.name.to_string());
            row().gap(6).align(Align::Center).child(key_mark(color)).child(name)
        }))
    }
}

fn extent(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    values.filter(|value| value.is_finite()).fold(None, |all, value| {
        Some(all.map_or((value, value), |(least, most): (f64, f64)| (least.min(value), most.max(value))))
    })
}

fn numbers<M: Clone + Send + Sync + 'static>(props: &LineChartProps) -> Element<M> {
    let mut places: Vec<f64> = props.lines.iter().flat_map(|line| line.points.iter().map(|(at, _)| *at)).collect();
    places.sort_by(f64::total_cmp);
    places.dedup();
    let count = places.len();
    let columns = props.lines.iter().enumerate();
    let columns = columns.map(|(place, line)| Column::new(line.name.clone(), 120.0).numeric().key(place.to_string()));
    let columns = [Column::new("", 140.0)].into_iter().chain(columns).collect();
    let source = (props.clone(), Arc::<[f64]>::from(places));
    let cells = Cells::of(source, |(props, places), row, column| match column.checked_sub(1) {
        None => props.across_words.call(places[row]),
        Some(line) => props.lines[line].at(places[row]).map_or_else(String::new, |value| props.up_words.call(value)),
    });
    let shown =
        TableProps { selects: Selects::Block, pinned: 1, ..TableProps::new(props.name.clone(), columns, count, cells) };
    column().height(props.height).child(table(shown))
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &LineChartProps) -> Element<M> {
    let theme = theme(cx);
    let pointed = cx.state("pointed", || None::<f64>);
    let place = cx.memo("place", (), Place::default);
    if props.as_table {
        return numbers(props);
    }
    let lines = &props.lines;
    let across = props.across.or_else(|| extent(lines.iter().flat_map(|line| line.points.iter().map(|(at, _)| *at))));
    let across = across.unwrap_or((0.0, 1.0));
    let steps = (f64::from(props.height) / APART).max(1.0);
    let (least, most) = extent(lines.iter().flat_map(Line::values)).unwrap_or((0.0, 1.0));
    let own = props.up_marks.as_ref().filter(|marks| !marks.is_empty()).map(|marks| marks.to_vec());
    let up = props.up.unwrap_or_else(|| match &own {
        Some(own) => extent(own.iter().copied().chain([least, most])).unwrap_or((least, most)),
        None => {
            let marks = round_steps((least.min(0.0), most.max(0.0)), steps);
            (marks[0], marks[marks.len() - 1])
        }
    });
    let within = |mark: &f64| (up.0..=up.1).contains(mark);
    let marks: Vec<f64> = own.unwrap_or_else(|| round_steps(up, steps)).into_iter().filter(within).collect();
    let color = |(order, line): (usize, &Line)| (line.points.clone(), line.color.unwrap_or(theme.series(order)));
    let dark = theme.is_dark();
    let chart = Chart {
        props,
        theme,
        plot: Plot {
            lines: lines.iter().enumerate().map(color).collect(),
            across,
            up,
            marks: if props.axes { marks.clone() } else { Vec::new() },
            grid: theme.line.mix(theme.surface, if dark { 0.35 } else { 0.4 }),
            axis: theme.muted.mix(theme.surface, 0.4),
            // Light mixes as light does, so the same amount shows far more on a dark background.
            filled: props.filled.then_some(if dark { 0.05 } else { 0.14 }),
        },
    };

    let point = pointed.setter();
    let (near, steer) = (props.lines.clone(), props.lines.clone());
    let nearest = move |lines: &[Line], at: f64| {
        let places = lines.iter().filter_map(|line| line.nearest(at)).filter(|at| (across.0..=across.1).contains(at));
        places.min_by(|one, other| (one - at).abs().total_cmp(&(other - at).abs()))
    };
    let follow = move |event: &PointerEvent| {
        let part = f64::from(event.local.x / event.size.width.max(1.0));
        point.set(nearest(&near, across.0 + part * (across.1 - across.0)))
    };
    let there = |at: &f64| (across.0..=across.1).contains(at) && lines.iter().any(|line| line.at(*at).is_some());
    let at = pointed.get().filter(there);
    let step = move |direction: Direction| {
        let places = steer.iter().flat_map(|line| line.points.iter());
        let places = places.filter(|(at, value)| value.is_finite() && (across.0..=across.1).contains(at));
        let places = places.map(|(at, _)| *at);
        let to = match (direction, at) {
            (Direction::Left, Some(now)) => places.filter(|at| *at < now).max_by(f64::total_cmp),
            (Direction::Right, Some(now)) => places.filter(|at| *at > now).min_by(f64::total_cmp),
            (Direction::Left, None) => places.max_by(f64::total_cmp),
            (Direction::Right, None) => places.min_by(f64::total_cmp),
            _ => None,
        };
        to.map(|to| point.set(Some(to)))
    };
    let newest = extent(lines.iter().flat_map(|line| line.nearest(across.1))).map(|(_, last)| last);
    let size = Size::new(place.get().width, props.height);
    let figure = stack()
        .key(&*props.name)
        .place_in(&place)
        .width(Length::Fill(1.0))
        .height(props.height)
        .shrink(0)
        .radius(4)
        .focused(move |paint| paint.outline(2, theme.focus))
        .focusable(true)
        .on_nav(step)
        .on_focus(move |has| (!has).then(|| point.set(None)))
        .on_move(follow)
        .on_hover(move |over| (!over).then(|| point.set(None)))
        .role(Role::Chart)
        .label(&*props.title)
        .value_text(at.or(newest).map_or_else(String::new, |at| chart.reading(at)))
        .child(painted(chart.plot.clone(), paint).fill().decorative())
        .children(at.map(|at| chart.pointed(at, size)).into_iter().flatten());
    if !props.axes {
        return figure;
    }

    let names: Vec<String> = marks.iter().map(|mark| props.up_words.call(*mark)).collect();
    let letters = names.iter().map(|name| name.chars().count()).max().unwrap_or(0);
    let gutter = letters as f32 * (theme.text_size - 2.0) * LETTER + 10.0;
    let line = theme.text_size + 2.0;
    let beside = marks.iter().zip(names).map(|(mark, name)| {
        let top = chart.plot.place((0.0, *mark), size).y - line * 0.5 + 2.0;
        let name = small(&theme, name).no_wrap().text_align(TextAlign::End).height(line);
        name.width(gutter - 8.0).absolute().margin(Insets { top, ..Insets::ZERO })
    });
    let beside = stack().width(gutter).shrink(0).height(props.height).decorative().children(beside);
    let count = if size.width > 0.0 { f64::from((size.width / ROOM).floor().clamp(1.0, 12.0)) } else { NAMES };
    let below = props.across_marks.as_ref().map_or_else(|| round_steps(across, count), |stops| stops.to_vec());
    let below = below.into_iter().filter(|at| (across.0..=across.1).contains(at));
    let mut before = 0.0;
    let mut named = row().expand(1).height(line + 2.0);
    for at in below {
        let part = share(across, at) as f32;
        let (left, align) = match part {
            part if part > 0.97 => (-ROOM, TextAlign::End),
            _ => (-ROOM * 0.5, TextAlign::Center),
        };
        let name = small(&theme, props.across_words.call(at)).no_wrap().text_align(align).width(ROOM);
        let name = stack().width(0).child(name.absolute().margin(Insets { left, ..Insets::ZERO }));
        named = named.child(column().expand(part - before)).child(name);
        before = part;
    }
    let below = row().padding(Insets { left: gutter, ..Insets::ZERO }).decorative();
    let below = below.child(named.child(column().expand(1.0 - before)));
    column()
        .gap(8)
        .child((lines.len() > 1).then(|| row().justify(Justify::Start).child(chart.legend())))
        .child(column().gap(4).child(row().child(beside).child(figure.shrink(1).expand(1))).child(below))
}

/// Pointing at it, or left and right while it has the focus, shows every line's value there.
pub fn line_chart<M: Clone + Send + Sync + 'static>(props: LineChartProps) -> Element<M> {
    component(render::<M>, props)
}
