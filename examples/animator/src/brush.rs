use std::collections::HashMap;

use guipui::geometry::Point;

use crate::raster::{Area, CLEAR, Pixel, Raster, TILE, TILE_PIXELS, Tiling, ink, mul, over, place_in_tile, scaled};

const FLATNESS: f32 = 0.1;
const MOST_PIECES: f32 = 64.0;
const STEADIEST: f32 = 0.92;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tip {
    Paint([u8; 3]),
    Erase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brush {
    pub tip: Tip,
    pub size: f32,
    pub opacity: u8,
    pub smoothing: f32,
}

#[derive(Clone, Copy)]
struct Piece {
    from: Point,
    to: Point,
}

impl Piece {
    fn distance(&self, point: Point) -> f32 {
        let along = self.to - self.from;
        let offset = point - self.from;
        let length_squared = along.x * along.x + along.y * along.y;
        let reach = match length_squared > 0.0 {
            true => ((offset.x * along.x + offset.y * along.y) / length_squared).clamp(0.0, 1.0),
            false => 0.0,
        };
        Point::new(offset.x - along.x * reach, offset.y - along.y * reach).length()
    }

    fn area(&self, radius: f32) -> Area {
        let reach = radius + 1.0;
        Area {
            left: (self.from.x.min(self.to.x) - reach).floor() as i32,
            top: (self.from.y.min(self.to.y) - reach).floor() as i32,
            right: (self.from.x.max(self.to.x) + reach).ceil() as i32,
            bottom: (self.from.y.max(self.to.y) + reach).ceil() as i32,
        }
    }
}

fn middle(first: Point, second: Point) -> Point {
    Point::new((first.x + second.x) * 0.5, (first.y + second.y) * 0.5)
}

fn curve(from: Point, control: Point, to: Point) -> Vec<Piece> {
    let bend = Point::new(from.x - 2.0 * control.x + to.x, from.y - 2.0 * control.y + to.y).length();
    let count = (bend / (4.0 * FLATNESS)).sqrt().ceil().clamp(1.0, MOST_PIECES) as usize;
    let at = |step: usize| {
        let along = step as f32 / count as f32;
        let (near, far) = ((1.0 - along) * (1.0 - along), along * along);
        let bent = 2.0 * along * (1.0 - along);
        Point::new(from.x * near + control.x * bent + to.x * far, from.y * near + control.y * bent + to.y * far)
    };
    (0..count).map(|step| Piece { from: at(step), to: at(step + 1) }).collect()
}

pub struct Stroke {
    brush: Brush,
    before: Raster,
    after: Raster,
    cover: HashMap<u32, Box<[u8; TILE_PIXELS]>>,
    settled: Point,
    steadied: Point,
    pointer: Point,
    tail: Vec<Piece>,
}

impl Stroke {
    pub fn begin(on: &Raster, brush: Brush, at: Point) -> Stroke {
        let mut stroke = Stroke {
            brush,
            before: on.clone(),
            after: on.clone(),
            cover: HashMap::new(),
            settled: at,
            steadied: at,
            pointer: at,
            tail: Vec::new(),
        };
        let area = stroke.settle(&[Piece { from: at, to: at }]);
        stroke.blend(&area);
        stroke
    }

    pub fn drawn(&self) -> &Raster {
        &self.after
    }

    pub fn extend(&mut self, to: Point) {
        if to == self.pointer {
            return;
        }
        let share = 1.0 - self.brush.smoothing.clamp(0.0, 1.0) * STEADIEST;
        let last = self.steadied;
        let steadied = Point::new(last.x + (to.x - last.x) * share, last.y + (to.y - last.y) * share);
        let next = middle(last, steadied);
        let settled = self.settle(&curve(self.settled, last, next));
        let old_tail = self.tail_area();
        self.settled = next;
        self.steadied = steadied;
        self.pointer = to;
        self.tail = vec![Piece { from: next, to: steadied }, Piece { from: steadied, to }];
        let area = settled.joined(&old_tail).joined(&self.tail_area());
        self.blend(&area);
    }

    pub fn finish(mut self) -> Option<Raster> {
        let tail = std::mem::take(&mut self.tail);
        let area = self.settle(&tail);
        self.blend(&area);
        self.after.drop_blank_tiles();
        (self.after != self.before).then_some(self.after)
    }

    fn radius(&self) -> f32 {
        self.brush.size * 0.5
    }

    fn tail_area(&self) -> Area {
        self.tail.iter().fold(Area::NONE, |area, piece| area.joined(&piece.area(self.radius())))
    }

    fn settle(&mut self, pieces: &[Piece]) -> Area {
        let radius = self.radius();
        let mut whole = Area::NONE;
        for piece in pieces {
            let area = piece.area(radius).within(&self.before.tiling.whole());
            if area.is_empty() {
                continue;
            }
            whole = whole.joined(&area);
            for index in near(&self.before.tiling, &area, piece, radius) {
                let part = self.before.tiling.area(index).within(&area);
                let cover = self.cover.entry(index).or_insert_with(|| Box::new([0; TILE_PIXELS]));
                for y in part.top..part.bottom {
                    for x in part.left..part.right {
                        let place = &mut cover[place_in_tile(x, y)];
                        *place = (*place).max(covered(piece, radius, x, y));
                    }
                }
            }
        }
        whole
    }

    fn blend(&mut self, area: &Area) {
        let radius = self.radius();
        let tiling = self.before.tiling;
        for index in tiling.touching(area) {
            let part = tiling.area(index).within(area);
            let tail: Vec<&Piece> = self.tail.iter().filter(|piece| reaches(&tiling, index, piece, radius)).collect();
            let settled = self.cover.get(&index);
            let was_drawn = self.after.tile(index).is_some();
            if settled.is_none() && tail.is_empty() && !was_drawn {
                continue;
            }
            let before = self.before.tile(index).cloned();
            let after = self.after.tile_mut(index);
            for y in part.top..part.bottom {
                for x in part.left..part.right {
                    let place = place_in_tile(x, y);
                    let cover = settled.map_or(0, |cover| cover[place]);
                    let cover = tail.iter().fold(cover, |cover, piece| match cover {
                        255 => 255,
                        _ => cover.max(covered(piece, radius, x, y)),
                    });
                    let under = before.as_ref().map_or(CLEAR, |tile| tile[place]);
                    after[place] = self.brush.mark(under, cover);
                }
            }
        }
    }
}

impl Brush {
    fn mark(&self, under: Pixel, cover: u8) -> Pixel {
        if cover == 0 {
            return under;
        }
        let strength = mul(cover, self.opacity);
        match self.tip {
            Tip::Paint(color) => over(ink(color, strength), under),
            Tip::Erase => scaled(under, 255 - strength),
        }
    }
}

fn covered(piece: &Piece, radius: f32, x: i32, y: i32) -> u8 {
    let distance = piece.distance(Point::new(x as f32 + 0.5, y as f32 + 0.5));
    ((radius + 0.5 - distance).clamp(0.0, 1.0) * 255.0).round() as u8
}

fn reaches(tiling: &Tiling, index: u32, piece: &Piece, radius: f32) -> bool {
    let half = TILE as f32 * 0.5;
    let area = tiling.area(index);
    let center = Point::new(area.left as f32 + half, area.top as f32 + half);
    piece.distance(center) <= radius + 1.0 + half * std::f32::consts::SQRT_2
}

fn near(tiling: &Tiling, area: &Area, piece: &Piece, radius: f32) -> Vec<u32> {
    tiling.touching(area).filter(|index| reaches(tiling, *index, piece, radius)).collect()
}
