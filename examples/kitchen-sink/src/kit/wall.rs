//! Three pictures that hang on a wall, each drawn by something else.

use guipui::geometry::{Point, Rect};
use guipui::paint::Color;
use guipui_2d::camera::Camera;
use guipui_2d::frame::Frame;
use guipui_2d::paper::Paper;
use guipui_2d::scene;
use guipui_2d::shape::{circle, line, rect};
use guipui_2d::sheet::{Cell, Sheet, sprite};
use guipui_model::element;
use guipui_model::stage::View;

use crate::kit::pond::{Pond, draw_pond};
use crate::kit::room::BLOCKS;

const WIDE: u32 = 320;
const TALL: u32 = 240;
const APART: f32 = 190.0;
const ROPE: f32 = 70.0;
const PAINTS: [Color; 4] = [
    Color::srgb(0.9, 0.3, 0.3),
    Color::srgb(0.25, 0.5, 0.9),
    Color::srgb(0.95, 0.75, 0.25),
    Color::srgb(0.3, 0.7, 0.45),
];

#[derive(Clone)]
pub struct Wall {
    paper: Paper,
    splashes: u32,
    pub hung: Hung,
}

#[derive(Clone, PartialEq)]
pub struct Hung([Cell; 3]);

impl Wall {
    pub fn new() -> Wall {
        let view = View { background: Color::srgb(0.12, 0.1, 0.16), ..View::default() };
        let (pond, blocks) = (scene::brought(Pond { fish: 8 }, draw_pond), element::brought(&BLOCKS, None, view));
        let paper = Paper::new(WIDE, TALL);
        let hung = [Sheet::shown(pond, WIDE, TALL), Sheet::shown(blocks, WIDE, TALL), paper.sheet().clone()];
        let mut wall = Wall { paper, splashes: 0, hung: Hung(hung.map(|sheet| sheet.whole())) };
        wall.clear();
        (0..6).for_each(|_| wall.splash());
        wall
    }

    pub fn clear(&mut self) {
        self.paper.draw(|frame| frame.background(Color::srgb(0.96, 0.94, 0.9)));
    }

    /// Only this one is drawn. The paper has the others.
    pub fn splash(&mut self) {
        let chance = |salt: f32| ((self.splashes as f32 * 12.989 + salt).sin() * 43_758.547).rem_euclid(1.0);
        let middle = Point::new(chance(1.0) * WIDE as f32, chance(2.0) * TALL as f32);
        let paint = PAINTS[self.splashes as usize % PAINTS.len()].with_alpha(0.85);
        self.paper.draw(|frame| {
            frame.draw(circle(middle, 14.0 + chance(3.0) * 26.0, paint));
            for drop in 0..9 {
                let (turn, away) =
                    (chance(4.0 + drop as f32) * std::f32::consts::TAU, 30.0 + chance(20.0 + drop as f32) * 50.0);
                frame.draw(circle(
                    middle + Point::new(turn.cos(), turn.sin()) * away,
                    2.0 + chance(drop as f32) * 5.0,
                    paint,
                ));
            }
        });
        self.splashes += 1;
    }
}

pub fn draw_wall(frame: &mut Frame, hung: &Hung) {
    frame.background(Color::srgb(0.8, 0.76, 0.7));
    frame.camera(Camera::seeing(260.0).toward((0.0, 0.0)));
    for (place, picture) in hung.0.iter().enumerate() {
        let turned = (frame.time() * 0.9 + place as f32 * 1.7).sin() * 0.07;
        let nail = Point::new((place as f32 - 1.0) * APART, -110.0);
        let below = |across: f32, down: f32| {
            let (sin, cos) = turned.sin_cos();
            nail + Point::new(across * cos - down * sin, across * sin + down * cos)
        };
        let middle = below(0.0, ROPE + 60.0);
        frame.draw(line([below(-60.0, ROPE), nail, below(60.0, ROPE)], 1.5, Color::srgb(0.35, 0.3, 0.28)));
        let edge = Rect::new(middle.x - 84.0, middle.y - 64.0, 168.0, 128.0);
        frame.draw(rect(edge, Color::srgb(0.3, 0.2, 0.15)).rounded(3.0).turned(turned));
        frame.draw(sprite(picture, middle).sized(160.0, 120.0).turned(turned));
        frame.draw(circle(nail, 3.0, Color::srgb(0.25, 0.22, 0.2)));
    }
    frame.again();
}
