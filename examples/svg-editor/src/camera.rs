use guipui::geometry::Point as UiPoint;
use guipui::geometry::Rect as UiRect;
use guipui::geometry::Size as UiSize;
use kurbo::{Affine, Point, Rect, Vec2};

pub const NEAREST: f64 = 64.0;
pub const FURTHEST: f64 = 0.02;
const MARGIN: f64 = 48.0;
const STEPS: [f64; 17] = [0.02, 0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 8.0, 16.0, 32.0, 64.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub corner: Point,
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera { corner: Point::ZERO, zoom: 1.0 }
    }
}

impl Camera {
    pub fn to_page(&self, point: UiPoint) -> Point {
        self.corner + Vec2::new(f64::from(point.x), f64::from(point.y)) / self.zoom
    }

    pub fn to_screen(&self, point: Point) -> UiPoint {
        let from = (point - self.corner) * self.zoom;
        UiPoint::new(from.x as f32, from.y as f32)
    }

    pub fn affine(&self) -> Affine {
        Affine::scale(self.zoom) * Affine::translate(-self.corner.to_vec2())
    }

    pub fn rect(&self, rect: Rect) -> UiRect {
        let (start, end) = (self.to_screen(rect.origin()), self.to_screen(Point::new(rect.x1, rect.y1)));
        UiRect::new(start.x, start.y, end.x - start.x, end.y - start.y)
    }

    pub fn pan(&mut self, by: UiPoint) {
        self.corner += Vec2::new(f64::from(by.x), f64::from(by.y)) / self.zoom;
    }

    pub fn zoom_at(&mut self, at: UiPoint, zoom: f64) {
        let held = self.to_page(at);
        self.zoom = zoom.clamp(FURTHEST, NEAREST);
        self.corner = held - Vec2::new(f64::from(at.x), f64::from(at.y)) / self.zoom;
    }

    pub fn step(&self, nearer: bool) -> f64 {
        match nearer {
            true => STEPS.into_iter().find(|step| *step > self.zoom * 1.001).unwrap_or(NEAREST),
            false => STEPS.into_iter().rev().find(|step| *step < self.zoom * 0.999).unwrap_or(FURTHEST),
        }
    }

    pub fn show(&mut self, rect: Rect, within: UiSize) {
        let (width, height) = (f64::from(within.width), f64::from(within.height));
        let room = |side: f64| (side - MARGIN * 2.0).max(side * 0.5).max(1.0);
        let zoom = (room(width) / rect.width().max(1e-3)).min(room(height) / rect.height().max(1e-3));
        self.zoom = zoom.clamp(FURTHEST, NEAREST);
        self.centre(rect.center(), within);
    }

    pub fn centre(&mut self, on: Point, within: UiSize) {
        self.corner = on - Vec2::new(f64::from(within.width), f64::from(within.height)) / (2.0 * self.zoom);
    }
}
