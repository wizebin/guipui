use guipui::element::{Element, painted};
use guipui::geometry::{Point, Rect};
use guipui::paint::Color;
use guipui::paint::canvas::{Painter, Path};
use std::f32::consts::FRAC_PI_4;

const GRID: f32 = 20.0;
const WEIGHT: f32 = 1.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    Area,
    Window,
    Display,
    Everything,
    Copy,
    Folder,
    Download,
    Moon,
    Sun,
    Close,
    Stop,
    Next,
    Keyboard,
}

pub fn glyph<M: Clone>(shape: Glyph, ink: Color, side: f32) -> Element<M> {
    painted((shape, ink), draw).size(side, side).decorative()
}

fn draw(painter: &mut Painter, (shape, ink): &(Glyph, Color)) {
    let unit = painter.size().width / GRID;
    let ink = *ink;
    let at = |x: f32, y: f32| Point::new(x * unit, y * unit);
    let boxed = |x: f32, y: f32, width: f32, height: f32| Rect::new(x * unit, y * unit, width * unit, height * unit);
    let weight = WEIGHT * unit;
    match shape {
        Glyph::Area => {
            for (x, along) in [(3.0, 4.0), (17.0, -4.0)] {
                for (y, down) in [(3.0, 4.0), (17.0, -4.0)] {
                    painter.path(&[at(x + along, y), at(x, y), at(x, y + down)], weight, ink);
                }
            }
            painter.line(at(10.0, 7.5), at(10.0, 12.5), weight, ink);
            painter.line(at(7.5, 10.0), at(12.5, 10.0), weight, ink);
        }
        Glyph::Window => {
            painter.outline(boxed(2.0, 3.5, 16.0, 13.0), 2.5 * unit, weight, ink);
            painter.line(at(3.0, 7.6), at(17.0, 7.6), weight, ink);
            painter.circle(at(5.0, 5.7), 0.8 * unit, ink);
            painter.circle(at(7.4, 5.7), 0.8 * unit, ink);
        }
        Glyph::Display => {
            painter.outline(boxed(2.0, 3.0, 16.0, 11.0), 2.0 * unit, weight, ink);
            painter.line(at(10.0, 14.0), at(10.0, 17.0), weight, ink);
            painter.line(at(6.5, 17.2), at(13.5, 17.2), weight, ink);
        }
        Glyph::Everything => {
            painter.outline(boxed(1.0, 6.0, 9.6, 8.0), 1.5 * unit, weight, ink);
            painter.outline(boxed(12.0, 4.0, 7.0, 10.0), 1.5 * unit, weight, ink);
            painter.line(at(3.5, 17.0), at(16.5, 17.0), weight, ink);
        }
        Glyph::Copy => {
            painter.outline(boxed(7.0, 7.0, 10.0, 10.0), 2.0 * unit, weight, ink);
            painter.path(&[at(4.6, 12.6), at(3.8, 12.0), at(3.8, 3.8), at(12.0, 3.8), at(12.6, 4.6)], weight, ink);
        }
        Glyph::Folder => {
            let outline = [
                at(2.8, 15.5),
                at(2.8, 4.8),
                at(8.0, 4.8),
                at(10.0, 7.0),
                at(17.2, 7.0),
                at(17.2, 15.5),
                at(2.8, 15.5),
            ];
            painter.path(&outline, weight, ink);
        }
        Glyph::Download => {
            painter.line(at(10.0, 3.0), at(10.0, 12.0), weight, ink);
            painter.path(&[at(6.2, 8.6), at(10.0, 12.4), at(13.8, 8.6)], weight, ink);
            painter.path(&[at(3.5, 13.0), at(3.5, 16.8), at(16.5, 16.8), at(16.5, 13.0)], weight, ink);
        }
        Glyph::Moon => {
            let mut moon = Path::new();
            moon.move_to(at(11.5, 3.0));
            moon.curve_to(at(5.5, 2.6), at(2.4, 7.4), at(3.6, 11.8));
            moon.curve_to(at(5.2, 17.6), at(13.4, 18.8), at(16.8, 13.2));
            moon.curve_to(at(11.0, 14.6), at(7.6, 8.4), at(11.5, 3.0));
            moon.close();
            painter.fill(&moon, ink);
        }
        Glyph::Sun => {
            painter.circle(at(10.0, 10.0), 3.6 * unit, ink);
            for step in 0..8 {
                let (sin, cos) = (step as f32 * FRAC_PI_4).sin_cos();
                painter.line(
                    at(10.0 + cos * 6.0, 10.0 + sin * 6.0),
                    at(10.0 + cos * 7.8, 10.0 + sin * 7.8),
                    weight,
                    ink,
                );
            }
        }
        Glyph::Close => {
            painter.line(at(5.0, 5.0), at(15.0, 15.0), weight, ink);
            painter.line(at(15.0, 5.0), at(5.0, 15.0), weight, ink);
        }
        Glyph::Stop => painter.rect(boxed(4.5, 4.5, 11.0, 11.0), 2.5 * unit, ink),
        Glyph::Next => {
            painter.line(at(3.5, 10.0), at(16.0, 10.0), weight, ink);
            painter.path(&[at(11.5, 5.5), at(16.0, 10.0), at(11.5, 14.5)], weight, ink);
        }
        Glyph::Keyboard => {
            painter.outline(boxed(1.5, 4.5, 17.0, 11.0), 2.0 * unit, weight, ink);
            for x in [5.0, 8.3, 11.6, 15.0] {
                painter.circle(at(x, 8.4), 0.9 * unit, ink);
            }
            painter.line(at(6.5, 12.2), at(13.5, 12.2), weight, ink);
        }
    }
}
