use guipui::element::{Element, painted};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::canvas::{Painter, Path};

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

pub fn check<M>(side: f32, color: Color) -> Element<M> {
    painted(color, draw_check).size(side, side)
}

pub fn chevron<M>(side: f32, color: Color) -> Element<M> {
    painted(color, draw_chevron).size(side, side)
}
