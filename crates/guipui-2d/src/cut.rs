//! Any outline that doesn't cross itself, cut in triangles.

use glam::Vec2;

fn is_inside(place: Vec2, [one, two, three]: [Vec2; 3]) -> bool {
    let side = |from: Vec2, to: Vec2| (to - from).perp_dot(place - from);
    side(one, two) >= 0.0 && side(two, three) >= 0.0 && side(three, one) >= 0.0
}

/// How much is inside, which is less than nothing for one that goes round the other way.
pub fn signed(points: &[Vec2]) -> f32 {
    // From one of them, as far from 0, 0 there's too little room in a number for what's between them.
    let Some(first) = points.first() else { return 0.0 };
    points.windows(2).map(|side| (side[0] - first).perp_dot(side[1] - first)).sum::<f32>() * 0.5
}

/// The places of each triangle's corners among the points, which go round so that `signed` is positive.
pub fn triangles(points: &[Vec2]) -> Vec<[u32; 3]> {
    let mut left: Vec<usize> = (0..points.len()).collect();
    let mut cut = Vec::with_capacity(points.len().saturating_sub(2));
    let bend =
        |around: [usize; 3]| (points[around[1]] - points[around[0]]).perp_dot(points[around[2]] - points[around[1]]);
    let around = |left: &[usize], at: usize| {
        let count = left.len();
        [left[(at + count - 1) % count], left[at], left[(at + 1) % count]]
    };
    let mut inward: Vec<bool> = (0..left.len()).map(|at| bend(around(&left, at)) < 0.0).collect();
    let (mut at, mut passed) = (0, 0);
    while left.len() > 3 {
        let count = left.len();
        at %= count;
        let corner = around(&left, at);
        let places = corner.map(|place| points[place]);
        let blocks = |place: &usize| inward[*place] && !corner.contains(place) && is_inside(points[*place], places);
        // One that crosses itself can have nothing left to cut, and is cut anyway so that this ends.
        if (!inward[corner[1]] && !left.iter().any(blocks)) || passed > count {
            cut.push(corner.map(|place| place as u32));
            left.remove(at);
            passed = 0;
            for near in [at + count - 2, at] {
                let near = near % left.len();
                inward[left[near]] = bend(around(&left, near)) < 0.0;
            }
        } else {
            passed += 1;
        }
        // The next but one, so that what's round isn't cut as a fan of slivers.
        at += 1;
    }
    if let [one, two, three] = left[..] {
        cut.push([one, two, three].map(|place| place as u32));
    }
    cut
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::{signed, triangles};

    fn covered(points: &[Vec2]) -> f32 {
        triangles(points).iter().map(|corners| signed(&corners.map(|place| points[place as usize])).abs()).sum()
    }

    #[test]
    fn the_parts_of_an_outline_cover_it_once() {
        let star = (0..24).map(|at| Vec2::from_angle(at as f32 * 0.2618) * if at % 2 == 0 { 9.0 } else { 3.0 });
        let teeth = (0..40).map(|at| Vec2::new(40.0 - at as f32, if at % 2 == 0 { 9.0 } else { 1.0 }));
        let comb = [Vec2::ZERO, Vec2::new(41.0, 0.0)].into_iter().chain(teeth);
        for points in [star.collect::<Vec<_>>(), comb.collect()] {
            assert_eq!(triangles(&points).len(), points.len() - 2);
            assert!((covered(&points) - signed(&points)).abs() < 0.01, "{} of {}", covered(&points), signed(&points));
        }
    }

    #[test]
    fn one_that_crosses_itself_or_has_nothing_in_it_ends_too() {
        let crossed = [(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 4.0), (2.0, 9.0)].map(Vec2::from);
        assert_eq!(triangles(&crossed).len(), 3);
        assert_eq!(triangles(&[Vec2::ONE; 5]).len(), 3);
        assert!(triangles(&[Vec2::ONE; 2]).is_empty());
    }
}
