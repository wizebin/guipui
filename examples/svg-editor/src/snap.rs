use std::collections::HashSet;

use kurbo::{Point, Rect, Vec2};

use crate::scene::Scene;
use crate::shape::Kind;
use crate::xml::Key;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub upright: bool,
    pub at: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Rails {
    across: Vec<f64>,
    down: Vec<f64>,
}

fn sides(rect: Rect) -> ([f64; 3], [f64; 3]) {
    let middle = rect.center();
    ([rect.x0, middle.x, rect.x1], [rect.y0, middle.y, rect.y1])
}

fn nearest(own: &[f64], rails: &[f64], reach: f64) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for place in own {
        let after = rails.partition_point(|rail| rail < place);
        for rail in rails[after.saturating_sub(1)..].iter().take(2) {
            let by = rail - place;
            if by.abs() <= reach && best.is_none_or(|(least, _)| by.abs() < f64::abs(least)) {
                best = Some((by, *rail));
            }
        }
    }
    best
}

impl Rails {
    pub fn gather(scene: &Scene, page: Rect, moving: &[Key], area: Rect) -> Rails {
        let mut still: HashSet<Key> = HashSet::new();
        moving.iter().for_each(|key| still.extend(scene.within(*key).iter().map(|item| item.key)));
        let shapes = scene.items.iter().filter(|item| item.kind != Kind::Group && !item.hidden);
        let others = shapes.filter(|item| !still.contains(&item.key)).filter_map(|item| item.bounds);
        let mut rails = Rails::default();
        for rect in others.filter(|bounds| bounds.overlaps(area)).chain([page]) {
            let (across, down) = sides(rect);
            rails.across.extend(across);
            rails.down.extend(down);
        }
        rails.across.sort_by(f64::total_cmp);
        rails.down.sort_by(f64::total_cmp);
        rails
    }

    fn snap(&self, across: &[f64], down: &[f64], reach: f64) -> (Vec2, Vec<Guide>) {
        let (by_x, by_y) = (nearest(across, &self.across, reach), nearest(down, &self.down, reach));
        let guides =
            [by_x.map(|(_, at)| Guide { upright: true, at }), by_y.map(|(_, at)| Guide { upright: false, at })];
        let by = Vec2::new(by_x.map_or(0.0, |(by, _)| by), by_y.map_or(0.0, |(by, _)| by));
        (by, guides.into_iter().flatten().collect())
    }

    pub fn snap_rect(&self, rect: Rect, reach: f64) -> (Vec2, Vec<Guide>) {
        let (across, down) = sides(rect);
        self.snap(&across, &down, reach)
    }

    pub fn snap_point(&self, point: Point, reach: f64) -> (Point, Vec<Guide>) {
        let (by, guides) = self.snap(&[point.x], &[point.y], reach);
        (point + by, guides)
    }
}

pub fn constrain(along: Vec2, parts: f64) -> Vec2 {
    let step = std::f64::consts::TAU / parts;
    let toward = Vec2::from_angle((along.atan2() / step).round() * step);
    toward * along.dot(toward)
}
