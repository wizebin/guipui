//! Simple icons, drawn at whatever size they're shown.

use std::f32::consts::TAU;

use guipui::element::{Element, painted};
use guipui::geometry::{Point, Rect};
use guipui::paint::Color;
use guipui::paint::canvas::{Painter, Path};

/// Drawn on a square of 24, with round ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Icon {
    #[default]
    Grid,
    List,
    Alert,
    Cards,
    Person,
    Calendar,
    Left,
    Right,
    Down,
    Check,
    Close,
    Info,
    Warning,
    Plus,
    Minus,
    /// Dots to drag something by.
    Grip,
    Menu,
    More,
    Up,
    Play,
    Pause,
    Stop,
    Record,
    Bin,
    Pencil,
    Search,
    Copy,
    Folder,
    File,
    Download,
    Upload,
    Send,
    Refresh,
    Link,
    Eye,
    Heart,
    Star,
    Settings,
    Undo,
    Redo,
    Archive,
    Save,
    /// Two arrows past each other.
    Swap,
    /// Two sheets side by side.
    Compare,
    /// An arrow up or down a column, as for what it's sorted by.
    Ascending,
    Descending,
    Hidden,
    Key,
    /// The corners of what a camera looks at, as for a code to scan.
    Scan,
}

impl Icon {
    pub const ALL: [Icon; 49] = [
        Icon::Grid,
        Icon::List,
        Icon::Alert,
        Icon::Cards,
        Icon::Person,
        Icon::Calendar,
        Icon::Left,
        Icon::Right,
        Icon::Down,
        Icon::Check,
        Icon::Close,
        Icon::Info,
        Icon::Warning,
        Icon::Plus,
        Icon::Minus,
        Icon::Grip,
        Icon::Menu,
        Icon::More,
        Icon::Up,
        Icon::Play,
        Icon::Pause,
        Icon::Stop,
        Icon::Record,
        Icon::Bin,
        Icon::Pencil,
        Icon::Search,
        Icon::Copy,
        Icon::Folder,
        Icon::File,
        Icon::Download,
        Icon::Upload,
        Icon::Send,
        Icon::Refresh,
        Icon::Link,
        Icon::Eye,
        Icon::Heart,
        Icon::Star,
        Icon::Settings,
        Icon::Undo,
        Icon::Redo,
        Icon::Archive,
        Icon::Save,
        Icon::Swap,
        Icon::Compare,
        Icon::Ascending,
        Icon::Descending,
        Icon::Hidden,
        Icon::Key,
        Icon::Scan,
    ];
}

/// Points along a part of a circle. It goes clockwise from the right, and `from` and `to` are in turns.
fn arc(x: f32, y: f32, radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let steps = ((to - from).abs() * 48.0).ceil().max(2.0) as usize;
    let along = |step: usize| {
        let (sin, cos) = ((from + (to - from) * step as f32 / steps as f32) * TAU).sin_cos();
        (x + cos * radius, y + sin * radius)
    };
    (0..=steps).map(along).collect()
}

struct Pen<'a, 'b> {
    painter: &'a mut Painter<'b>,
    scale: f32,
    color: Color,
}

const STROKE: f32 = 2.0;

impl Pen<'_, '_> {
    fn at(&self, x: f32, y: f32) -> Point {
        Point::new(x * self.scale, y * self.scale)
    }

    fn line(&mut self, points: &[(f32, f32)]) {
        let mut path = Path::new();
        for (index, (x, y)) in points.iter().enumerate() {
            let point = self.at(*x, *y);
            if index == 0 { path.move_to(point) } else { path.line_to(point) }
        }
        self.painter.stroke(&path, STROKE * self.scale, self.color);
    }

    fn filled(&mut self, points: &[(f32, f32)]) {
        let points: Vec<Point> = points.iter().map(|(x, y)| self.at(*x, *y)).collect();
        let path = Path::polygon(&points);
        self.painter.fill(&path, self.color);
        self.painter.stroke(&path, STROKE * self.scale, self.color);
    }

    fn closed(&mut self, points: &[(f32, f32)]) {
        let points: Vec<Point> = points.iter().map(|(x, y)| self.at(*x, *y)).collect();
        self.painter.stroke(&Path::polygon(&points), STROKE * self.scale, self.color);
    }

    fn dot(&mut self, x: f32, y: f32, radius: f32) {
        let center = self.at(x, y);
        self.painter.circle(center, radius * self.scale, self.color);
    }

    fn ring(&mut self, x: f32, y: f32, radius: f32) {
        let side = radius * 2.0 + STROKE;
        self.frame(x - side * 0.5, y - side * 0.5, side, side, side * 0.5);
    }

    fn frame(&mut self, x: f32, y: f32, width: f32, height: f32, radius: f32) {
        let scale = self.scale;
        let rect = Rect::new(x * scale, y * scale, width * scale, height * scale);
        self.painter.outline(rect, radius * scale, STROKE * scale, self.color);
    }
}

fn paint(painter: &mut Painter, (icon, color): &(Icon, Color)) {
    let scale = painter.size().width / 24.0;
    let mut pen = Pen { painter, scale, color: *color };
    match icon {
        Icon::Grid => {
            for (x, y) in [(3.0, 3.0), (13.0, 3.0), (3.0, 13.0), (13.0, 13.0)] {
                pen.frame(x, y, 8.0, 8.0, 2.8);
            }
        }
        Icon::List => {
            for y in [5.0, 12.0, 19.0] {
                pen.dot(4.0, y, 1.9);
                pen.line(&[(9.5, y), (20.5, y)]);
            }
        }
        Icon::Alert => {
            pen.line(&[(12.0, 4.5), (12.0, 14.0)]);
            pen.dot(12.0, 19.0, 1.5);
        }
        Icon::Cards => {
            pen.line(&[(8.0, 3.0), (16.0, 3.0)]);
            pen.line(&[(6.0, 7.0), (18.0, 7.0)]);
            pen.frame(3.0, 10.0, 18.0, 12.0, 3.5);
        }
        Icon::Person => {
            pen.ring(12.0, 7.0, 4.0);
            let mut body = Path::new();
            body.move_to(pen.at(4.0, 20.5));
            body.curve_to(pen.at(4.0, 12.8), pen.at(20.0, 12.8), pen.at(20.0, 20.5));
            body.close();
            pen.painter.stroke(&body, STROKE * scale, *color);
        }
        Icon::Calendar => {
            pen.frame(3.0, 4.5, 18.0, 17.0, 3.0);
            pen.line(&[(4.0, 10.0), (20.0, 10.0)]);
            pen.line(&[(8.0, 2.5), (8.0, 6.0)]);
            pen.line(&[(16.0, 2.5), (16.0, 6.0)]);
        }
        Icon::Left => pen.line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)]),
        Icon::Right => pen.line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]),
        Icon::Down => pen.line(&[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)]),
        Icon::Check => pen.line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
        Icon::Close => {
            pen.line(&[(6.5, 6.5), (17.5, 17.5)]);
            pen.line(&[(17.5, 6.5), (6.5, 17.5)]);
        }
        Icon::Info => {
            pen.ring(12.0, 12.0, 9.0);
            pen.dot(12.0, 7.8, 1.3);
            pen.line(&[(12.0, 11.5), (12.0, 16.5)]);
        }
        Icon::Warning => {
            pen.line(&[(12.0, 3.5), (22.0, 20.5), (2.0, 20.5), (12.0, 3.5), (13.0, 5.2)]);
            pen.line(&[(12.0, 10.0), (12.0, 13.8)]);
            pen.dot(12.0, 17.2, 1.2);
        }
        Icon::Plus => {
            pen.line(&[(12.0, 5.5), (12.0, 18.5)]);
            pen.line(&[(5.5, 12.0), (18.5, 12.0)]);
        }
        Icon::Minus => pen.line(&[(5.5, 12.0), (18.5, 12.0)]),
        Icon::More => {
            for x in [5.5, 12.0, 18.5] {
                pen.dot(x, 12.0, 1.8);
            }
        }
        Icon::Up => pen.line(&[(6.0, 14.5), (12.0, 8.5), (18.0, 14.5)]),
        Icon::Play => pen.filled(&[(8.0, 5.5), (18.5, 12.0), (8.0, 18.5)]),
        Icon::Pause => {
            pen.filled(&[(7.0, 6.0), (9.0, 6.0), (9.0, 18.0), (7.0, 18.0)]);
            pen.filled(&[(15.0, 6.0), (17.0, 6.0), (17.0, 18.0), (15.0, 18.0)]);
        }
        Icon::Stop => pen.filled(&[(7.0, 7.0), (17.0, 7.0), (17.0, 17.0), (7.0, 17.0)]),
        Icon::Record => pen.dot(12.0, 12.0, 7.0),
        Icon::Undo | Icon::Redo => {
            let across = |x: f32| if *icon == Icon::Undo { x } else { 24.0 - x };
            let mut way = vec![(4.0, 8.5), (14.5, 8.5)];
            way.extend(arc(14.5, 14.0, 5.5, -0.25, 0.25));
            way.push((9.0, 19.5));
            pen.line(&way.iter().map(|(x, y)| (across(*x), *y)).collect::<Vec<_>>());
            pen.line(&[(8.5, 4.0), (4.0, 8.5), (8.5, 13.0)].map(|(x, y)| (across(x), y)));
        }
        Icon::Archive => {
            pen.frame(2.5, 3.5, 19.0, 5.5, 1.5);
            pen.line(&[(4.5, 9.0), (4.5, 20.5), (19.5, 20.5), (19.5, 9.0)]);
            pen.line(&[(9.5, 13.0), (14.5, 13.0)]);
        }
        Icon::Save => {
            pen.closed(&[(3.5, 3.5), (16.0, 3.5), (20.5, 8.0), (20.5, 20.5), (3.5, 20.5)]);
            pen.line(&[(7.5, 3.5), (7.5, 8.5), (14.5, 8.5), (14.5, 3.5)]);
            pen.line(&[(7.0, 20.5), (7.0, 13.5), (17.0, 13.5), (17.0, 20.5)]);
        }
        Icon::Swap => {
            pen.line(&[(4.0, 8.0), (20.0, 8.0)]);
            pen.line(&[(16.0, 4.0), (20.0, 8.0), (16.0, 12.0)]);
            pen.line(&[(20.0, 16.0), (4.0, 16.0)]);
            pen.line(&[(8.0, 12.0), (4.0, 16.0), (8.0, 20.0)]);
        }
        Icon::Compare => {
            pen.line(&[(9.0, 4.0), (3.5, 4.0), (3.5, 20.0), (9.0, 20.0)]);
            pen.line(&[(15.0, 4.0), (20.5, 4.0), (20.5, 20.0), (15.0, 20.0)]);
            pen.line(&[(12.0, 2.5), (12.0, 21.5)]);
        }
        Icon::Ascending | Icon::Descending => {
            let down = |y: f32| if *icon == Icon::Ascending { y } else { 24.0 - y };
            pen.line(&[(12.0, down(19.0)), (12.0, down(5.0))]);
            pen.line(&[(6.5, down(10.5)), (12.0, down(5.0)), (17.5, down(10.5))]);
        }
        Icon::Hidden => {
            pen.line(&[(2.5, 10.0), (6.5, 14.0), (12.0, 15.5), (17.5, 14.0), (21.5, 10.0)]);
            pen.line(&[(12.0, 15.5), (12.0, 19.0)]);
            pen.line(&[(6.5, 14.0), (4.5, 17.0)]);
            pen.line(&[(17.5, 14.0), (19.5, 17.0)]);
        }
        Icon::Bin => {
            pen.line(&[(4.0, 6.5), (20.0, 6.5)]);
            pen.line(&[(9.0, 6.0), (9.0, 3.5), (15.0, 3.5), (15.0, 6.0)]);
            pen.line(&[(6.0, 7.0), (7.0, 20.5), (17.0, 20.5), (18.0, 7.0)]);
            pen.line(&[(10.0, 11.0), (10.0, 16.5)]);
            pen.line(&[(14.0, 11.0), (14.0, 16.5)]);
        }
        Icon::Pencil => {
            pen.closed(&[(4.0, 20.0), (5.0, 15.5), (16.0, 4.5), (19.5, 8.0), (8.5, 19.0)]);
            pen.line(&[(13.5, 7.0), (17.0, 10.5)]);
        }
        Icon::Search => {
            pen.ring(10.5, 10.5, 6.5);
            pen.line(&[(15.5, 15.5), (20.5, 20.5)]);
        }
        Icon::Copy => {
            pen.frame(8.0, 8.0, 13.0, 13.0, 2.5);
            pen.line(&[(5.0, 15.5), (4.0, 15.5), (4.0, 4.0), (15.5, 4.0), (15.5, 5.0)]);
        }
        Icon::Folder => {
            pen.closed(&[(3.0, 19.5), (3.0, 5.0), (9.0, 5.0), (11.5, 8.0), (21.0, 8.0), (21.0, 19.5)]);
        }
        Icon::File => {
            pen.closed(&[(5.0, 21.0), (5.0, 3.0), (14.0, 3.0), (19.0, 8.0), (19.0, 21.0)]);
            pen.line(&[(13.5, 3.5), (13.5, 8.5), (18.5, 8.5)]);
        }
        Icon::Download | Icon::Upload => {
            let (tip, end) = if *icon == Icon::Download { (15.5, 3.5) } else { (3.5, 15.5) };
            let wing = tip + if tip > end { -4.5 } else { 4.5 };
            pen.line(&[(12.0, end), (12.0, tip)]);
            pen.line(&[(7.5, wing), (12.0, tip), (16.5, wing)]);
            pen.line(&[(4.0, 16.0), (4.0, 20.5), (20.0, 20.5), (20.0, 16.0)]);
        }
        Icon::Send => {
            pen.closed(&[(3.5, 11.0), (21.0, 3.0), (13.5, 20.5), (11.0, 13.0)]);
            pen.line(&[(11.0, 13.0), (15.0, 9.0)]);
        }
        Icon::Refresh => {
            pen.line(&arc(12.0, 12.0, 8.0, 0.08, 0.92));
            pen.line(&[(20.0, 3.5), (20.0, 8.5), (15.0, 8.5)]);
        }
        Icon::Link => {
            pen.line(&[(9.2, 14.8), (14.8, 9.2)]);
            let mut upper = arc(16.0, 8.0, 4.0, -0.375, 0.125);
            upper.insert(0, (10.2, 8.2));
            upper.push((15.8, 13.8));
            pen.line(&upper);
            let mut lower = arc(8.0, 16.0, 4.0, 0.125, 0.625);
            lower.insert(0, (13.8, 15.8));
            lower.push((8.2, 10.2));
            pen.line(&lower);
        }
        Icon::Eye => {
            let lid = |sign: f32| {
                (0..=16).map(move |step| {
                    let along = step as f32 / 16.0;
                    (2.5 + along * 19.0, 12.0 + sign * 6.5 * (along * TAU * 0.5).sin())
                })
            };
            pen.closed(&lid(-1.0).chain(lid(1.0).collect::<Vec<_>>().into_iter().rev().skip(1)).collect::<Vec<_>>());
            pen.dot(12.0, 12.0, 2.8);
        }
        Icon::Heart => {
            let around = |step: usize| {
                let (sin, cos) = (step as f32 / 48.0 * TAU).sin_cos();
                let tall = 13.0 * cos - 5.0 * (2.0 * cos * cos - 1.0) - 2.0 * (4.0 * cos.powi(3) - 3.0 * cos);
                (12.0 + 9.0 * sin.powi(3), 11.5 - tall * 0.55)
            };
            pen.closed(&(0..48).map(around).collect::<Vec<_>>());
        }
        Icon::Star => {
            let point = |step: usize| {
                let (sin, cos) = ((step as f32 / 10.0 - 0.25) * TAU).sin_cos();
                let reach = if step.is_multiple_of(2) { 9.5 } else { 4.2 };
                (12.0 + cos * reach, 12.7 + sin * reach)
            };
            pen.closed(&(0..10).map(point).collect::<Vec<_>>());
        }
        Icon::Settings => {
            for (y, x) in [(6.0, 15.5), (12.0, 8.5), (18.0, 13.5)] {
                pen.line(&[(4.0, y), (20.0, y)]);
                pen.dot(x, y, 2.9);
            }
        }
        Icon::Key => {
            pen.ring(8.0, 12.0, 4.5);
            pen.line(&[(12.5, 12.0), (21.0, 12.0), (21.0, 16.0)]);
            pen.line(&[(17.0, 12.0), (17.0, 15.0)]);
        }
        Icon::Scan => {
            for (x, y) in [(3.5, 3.5), (20.5, 3.5), (20.5, 20.5), (3.5, 20.5)] {
                let inward = |from: f32| if from < 12.0 { 5.0 } else { -5.0 };
                pen.line(&[(x + inward(x), y), (x, y), (x, y + inward(y))]);
            }
            pen.line(&[(7.0, 12.0), (17.0, 12.0)]);
        }
        Icon::Menu => {
            for y in [6.5, 12.0, 17.5] {
                pen.line(&[(4.0, y), (20.0, y)]);
            }
        }
        Icon::Grip => {
            for y in [6.0, 12.0, 18.0] {
                pen.dot(9.0, y, 1.6);
                pen.dot(15.0, y, 1.6);
            }
        }
    }
}

/// One of the icons, for an element that says in words what it does.
pub fn icon<M: Clone>(icon: Icon, side: f32, color: Color) -> Element<M> {
    painted((icon, color), paint).size(side, side).shrink(0).decorative()
}

/// The points are on a square of 16.
fn drawn(painter: &mut Painter, points: [(f32, f32); 3], width: f32, color: Color) {
    let unit = painter.size().width / 16.0;
    let [start, bend, end] = points.map(|(across, down)| Point::new(across * unit, down * unit));
    let mut path = Path::new();
    path.move_to(start);
    path.line_to(bend);
    path.line_to(end);
    painter.stroke(&path, width * unit, color);
}

fn draw_check(painter: &mut Painter, color: &Color) {
    drawn(painter, [(3.5, 8.5), (6.5, 11.5), (12.5, 4.5)], 2.2, *color);
}

fn draw_chevron(painter: &mut Painter, color: &Color) {
    drawn(painter, [(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)], 2.0, *color);
}

pub fn check<M: Clone>(side: f32, color: Color) -> Element<M> {
    painted(color, draw_check).size(side, side)
}

pub fn chevron<M: Clone>(side: f32, color: Color) -> Element<M> {
    painted(color, draw_chevron).size(side, side)
}
