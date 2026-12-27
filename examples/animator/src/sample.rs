use std::sync::Arc;

use guipui::geometry::Point;

use crate::brush::{Brush, Stroke, Tip};
use crate::document::Document;
use crate::fill::fill;
use crate::raster::{CLEAR, Raster};

const SKY: [u8; 3] = [253, 246, 227];
const INK: [u8; 3] = [32, 36, 48];

fn line(on: &Raster, color: [u8; 3], size: f32, points: &[(f32, f32)]) -> Raster {
    let brush = Brush { tip: Tip::Paint(color), size, opacity: 255, smoothing: 0.0 };
    let mut points = points.iter().map(|(x, y)| Point::new(*x, *y));
    let mut stroke = Stroke::begin(on, brush, points.next().unwrap());
    points.for_each(|point| stroke.extend(point));
    stroke.finish().unwrap_or_else(|| on.clone())
}

fn oval(x: f32, y: f32, wide: f32, tall: f32) -> Vec<(f32, f32)> {
    (0..=40)
        .map(|step| {
            let turn = step as f32 / 40.0 * std::f32::consts::TAU;
            (x + turn.cos() * wide, y + turn.sin() * tall)
        })
        .collect()
}

pub fn bounce() -> Document {
    let mut document = Document::new(1280, 720, 12);
    document.paper = SKY;
    let blank = Raster::new(1280, 720);
    let hills: Vec<(f32, f32)> =
        (0..=64).map(|step| (step as f32 * 20.0, 500.0 + (step as f32 * 0.32).sin() * 55.0)).collect();
    let hills = line(&blank, [102, 153, 92], 6.0, &hills);
    let mut scenery = fill(&hills, &document.flatten(0, CLEAR), (0, 0), SKY, 0, 0).unwrap_or(hills);
    let mut seen = document.clone();
    seen.set_cell(0, 0, scenery.clone());
    scenery = fill(&scenery, &seen.flatten(0, CLEAR), (640, 700), [139, 187, 116], 255, 60).unwrap();
    scenery = line(&scenery, [255, 202, 87], 120.0, &[(1080.0, 140.0)]);

    document.layer_mut(0).name = "Scenery".to_owned();
    document.add_layer(1);
    document.layer_mut(1).name = "Colour".to_owned();
    document.add_layer(2);
    document.layer_mut(2).name = "Lines".to_owned();
    for _ in 1..10 {
        document.add_frame(document.frames.len());
    }
    let scenery = Arc::new(scenery);
    for frame in 0..10 {
        document.layer_mut(0).cells[frame] = scenery.clone();
        let along = frame as f32 / 9.0;
        let bounce = (along * 2.0 * std::f32::consts::PI).sin().abs();
        let (x, y) = (170.0 + along * 940.0, 560.0 - bounce * 330.0);
        let squash = 1.0 - (1.0 - bounce).powi(4) * 0.35;
        let (wide, tall) = (62.0 / squash, 62.0 * squash);
        let outline = line(&blank, INK, 7.0, &oval(x, y, wide, tall));
        let shine = line(&outline, INK, 5.0, &[(x - 26.0, y - 24.0), (x - 14.0, y - 36.0), (x + 2.0, y - 40.0)]);
        document.set_cell(2, frame, shine);
        let mut apart = document.clone();
        apart.layer_mut(0).visible = false;
        let seen = apart.flatten(frame, CLEAR);
        let ball = fill(&blank, &seen, (x as u32, y as u32 + 10), [229, 84, 75], 255, 60).unwrap();
        document.set_cell(1, frame, ball);
    }
    document.frames[0].hold = 2;
    document.frames[9].hold = 3;
    document
}
