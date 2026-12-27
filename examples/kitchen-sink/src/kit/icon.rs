use std::f32::consts::TAU;

use guipui::element::{Element, painted};
use guipui::geometry::{Point, Rect};
use guipui::paint::Color;
use guipui::paint::canvas::{Painter, Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    Grip,
    Menu,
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

pub fn icon<M>(icon: Icon, side: f32, color: Color) -> Element<M> {
    painted((icon, color), paint).size(side, side).shrink(0).decorative()
}

pub fn arc(center: Point, radius: f32, from: f32, to: f32) -> Vec<Point> {
    let steps = ((to - from).abs() * TAU * radius.sqrt() * 2.0).ceil().max(2.0) as usize;
    let along = |step: usize| {
        let (sin, cos) = ((from + (to - from) * step as f32 / steps as f32) * TAU).sin_cos();
        Point::new(center.x + cos * radius, center.y + sin * radius)
    };
    (0..=steps).map(along).collect()
}
