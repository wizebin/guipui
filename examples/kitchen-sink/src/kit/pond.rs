use std::sync::LazyLock;

use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::paint::image::Pixmap;
use guipui_2d::frame::Frame;
use guipui_2d::shape::{area, circle, line};
use guipui_2d::sheet::{Frames, Sheet, sprite};

const WATER: Color = Color::srgb(0.07, 0.2, 0.34);
const SHADE: Color = Color::srgb(0.04, 0.13, 0.25);
const WEED: Color = Color::srgb(0.16, 0.45, 0.34);
const SKINS: [Color; 4] = [
    Color::srgb(1.0, 0.62, 0.3),
    Color::srgb(0.98, 0.84, 0.4),
    Color::srgb(0.95, 0.5, 0.6),
    Color::srgb(0.6, 0.85, 1.0),
];
const SIDE: u32 = 10;

/// A fish with its tail one way and the other. A dot is nothing, and an `o` is its eye.
const FISH: [&str; SIDE as usize] = [
    "....................",
    ".....###.......###..",
    "#..######.#..######.",
    "##.####o####.####o##",
    ".###########.#######",
    ".########..#########",
    "##.########.########",
    "#..######....######.",
    ".....##........##...",
    "....................",
];

/// An application would read a PNG with `Sheet::read`.
static SWIM: LazyLock<Frames> = LazyLock::new(|| {
    let texel = |letter: char| match letter {
        '#' => [255; 4],
        'o' => [20, 24, 40, 255],
        _ => [0; 4],
    };
    let data = FISH.iter().flat_map(|row| row.chars().take(2 * SIDE as usize).flat_map(texel)).collect();
    Sheet::new(Pixmap::picture(2 * SIDE, SIDE, data), SIDE).row(0).per_second(5.0)
});

#[derive(Clone, Copy, PartialEq)]
pub struct Pond {
    pub fish: usize,
}

/// From 0 to 1, and always the same for the same number.
fn chance(of: usize, salt: f32) -> f32 {
    (((of as f32 + 1.0) * 12.989 + salt * 78.233).sin() * 43_758.547).rem_euclid(1.0)
}

pub fn draw_pond(frame: &mut Frame, pond: &Pond) {
    let (Size { width, height }, time) = (frame.size(), frame.time());
    frame.background(WATER);
    let sand =
        (0..=40).map(|at| at as f32 / 40.0 * width).map(|x| Point::new(x, height - 24.0 - (x * 0.02).sin() * 10.0));
    frame.draw(area(sand, height, SHADE));
    for weed in 0..(width / 46.0) as usize {
        let root = Point::new(weed as f32 * 46.0 + chance(weed, 0.3) * 30.0, height);
        let tall = 40.0 + chance(weed, 0.7) * 50.0;
        let sway = |up: f32| ((time * 1.3 + root.x + up * 3.0).sin() * 9.0 * up, -tall * up);
        frame.draw(line((0..=8).map(|at| root + Point::from(sway(at as f32 / 8.0))), 4.0, WEED));
    }
    for fish in 0..pond.fish {
        let (size, speed, left) = (1.5 + chance(fish, 1.0) * 2.5, 18.0 + chance(fish, 2.0) * 50.0, fish % 2 == 0);
        let along = (chance(fish, 3.0) * (width + 80.0) + time * speed).rem_euclid(width + 80.0) - 40.0;
        let x = if left { width - along } else { along };
        let y = 20.0 + chance(fish, 4.0) * (height - 70.0) + (time + fish as f32).sin() * 6.0;
        let skin = SKINS[fish % SKINS.len()];
        frame.draw(sprite(SWIM.at(time + chance(fish, 5.0)), (x, y)).scaled(size).flipped(left).tinted(skin));
    }
    for bubble in 0..14 {
        let risen = (time * (14.0 + chance(bubble, 6.0) * 20.0) + chance(bubble, 7.0) * height).rem_euclid(height);
        let place = (chance(bubble, 8.0) * width + (time + bubble as f32).sin() * 4.0, height - risen);
        frame.draw(circle(place, 2.0 + chance(bubble, 9.0) * 4.0, Color::WHITE.with_alpha(0.4)).ring(1.2));
    }
    frame.again();
}
