use std::f32::consts::TAU;

use guipui::geometry::Point;

pub fn arc(center: Point, radius: f32, from: f32, to: f32) -> Vec<Point> {
    let steps = ((to - from).abs() * TAU * radius.sqrt() * 2.0).ceil().max(2.0) as usize;
    let along = |step: usize| {
        let (sin, cos) = ((from + (to - from) * step as f32 / steps as f32) * TAU).sin_cos();
        Point::new(center.x + cos * radius, center.y + sin * radius)
    };
    (0..=steps).map(along).collect()
}
