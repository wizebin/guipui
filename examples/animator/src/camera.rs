use guipui::geometry::{Point, Size};

use crate::raster::Tiling;

pub const CLOSEST: f32 = 32.0;
pub const FURTHEST: f32 = 0.05;
const FIT_MARGIN: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub zoom: f32,
    pub middle: Point,
    pub fits: bool,
}

impl Camera {
    pub fn fitting(stage: Size, canvas: Tiling) -> Camera {
        let (width, height) = (canvas.width as f32, canvas.height as f32);
        let across = (stage.width - FIT_MARGIN * 2.0) / width;
        let down = (stage.height - FIT_MARGIN * 2.0) / height;
        let zoom = across.min(down).clamp(FURTHEST, CLOSEST);
        Camera { zoom, middle: Point::new(width * 0.5, height * 0.5), fits: true }
    }

    pub fn corner(&self, stage: Size) -> Point {
        Point::new(
            (stage.width * 0.5 - self.middle.x * self.zoom).round(),
            (stage.height * 0.5 - self.middle.y * self.zoom).round(),
        )
    }

    pub fn to_canvas(self, stage: Size, at: Point) -> Point {
        let corner = self.corner(stage);
        Point::new((at.x - corner.x) / self.zoom, (at.y - corner.y) / self.zoom)
    }

    pub fn pan(&mut self, by: Point, canvas: Tiling) {
        self.fits = false;
        self.middle.x = (self.middle.x - by.x / self.zoom).clamp(0.0, canvas.width as f32);
        self.middle.y = (self.middle.y - by.y / self.zoom).clamp(0.0, canvas.height as f32);
    }

    pub fn zoom_by(&mut self, factor: f32, at: Point, stage: Size, canvas: Tiling) {
        let held = self.to_canvas(stage, at);
        self.fits = false;
        self.zoom = (self.zoom * factor).clamp(FURTHEST, CLOSEST);
        let away = Point::new(at.x - stage.width * 0.5, at.y - stage.height * 0.5);
        self.middle = Point::new(held.x - away.x / self.zoom, held.y - away.y / self.zoom);
        self.pan(Point::ZERO, canvas);
    }
}
