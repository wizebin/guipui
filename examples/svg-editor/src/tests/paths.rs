use std::collections::BTreeSet;

use kurbo::{Affine, ParamCurveNearest, Point, Shape, Vec2};

use crate::path::{Handle, PathData, Segment, SegmentKind, Side, through_trail};

fn near(one: Point, other: Point) -> bool {
    (one - other).hypot() < 0.05
}

fn same_shape(one: &PathData, other: &PathData) {
    let (first, second) = (one.to_bez(), other.to_bez());
    for (from, to) in [(&first, &second), (&second, &first)] {
        for segment in from.segments() {
            let middle = kurbo::ParamCurve::eval(&segment, 0.5);
            let off = to.segments().map(|it| it.nearest(middle, 1e-6).distance_sq).fold(f64::MAX, f64::min).sqrt();
            assert!(off < 0.05, "{middle:?} is {off} away");
        }
    }
}

#[test]
fn every_command_reads_and_writes_back_alike() {
    let text = "m10 20 l5 5 h10 v-3 H40 V50 c1 2 3 4 5 6 s7 8 9 10 q1 1 2 0 t4 4 a5 6 30 1 0 10 10 z l3 3 M1 1 L2 2 Z";
    let path = PathData::parse(text);
    assert!(path.segments.iter().any(|segment| matches!(segment, Segment::Arc { .. })), "arcs stay arcs");
    let again = PathData::parse(&path.write());
    assert_eq!(path.write(), again.write());
    same_shape(&path, &again);
    assert_eq!(PathData::parse("M0 0 L10 10 oops L5 5").segments.len(), 2, "up to the first mistake");
}

#[test]
fn turning_and_mirroring_an_arc_moves_every_point_of_it() {
    let path = PathData::parse("M0 0 A30 15 20 0 1 40 10");
    let changes = [
        Affine::rotate(0.7),
        Affine::FLIP_X,
        Affine::scale_non_uniform(2.0, 0.5),
        Affine::new([1.0, 0.4, 0.2, 1.3, 5.0, 6.0]),
    ];
    for change in changes {
        let moved = path.transformed(change);
        same_shape(&moved, &PathData::from_bez(&(change * path.to_bez())));
    }
}

#[test]
fn splitting_keeps_the_shape() {
    for text in ["M0 0 L10 0 L10 10 Z", "M0 0 C0 20 30 20 30 0", "M0 0 Q10 20 20 0", "M0 0 A10 10 0 1 1 15 5"] {
        let before = PathData::parse(text);
        for segment in 1..before.segments.len() {
            let mut after = before.clone();
            let anchor = after.split(segment, 0.3).expect("it splits");
            assert!(after.segments[anchor].end().is_some());
            same_shape(&before, &after);
        }
    }
}

#[test]
fn the_closing_side_is_a_side_like_any_other() {
    let mut path = PathData::parse("M0 0 L10 0 L10 10 Z");
    let (closing, along, distance) = path.nearest(Point::new(5.0, 5.0)).expect("there's a nearest");
    assert!(closing == 3 && (along - 0.5).abs() < 0.01 && distance < 0.01);
    path.convert(closing, SegmentKind::Arc);
    assert!(matches!(path.segments[3], Segment::Arc { .. }) && path.is_closed());
    assert_eq!(path.anchors().len(), 3, "the arc's end and the start are one point");
    path.move_anchors(&BTreeSet::from([0]), Vec2::new(-5.0, 0.0));
    assert_eq!(path.segments[0].end(), path.segments[3].end(), "and move as one");
}

#[test]
fn an_arc_bends_to_pass_through_a_point() {
    for through in [(20.0, -5.0), (20.0, 12.0), (20.0, 60.0), (5.0, -40.0)] {
        let through = Point::from(through);
        let mut path = PathData::parse("M0 0 L40 0");
        path.convert(1, SegmentKind::Arc);
        path.bend_arc(1, through);
        let off = path.nearest(through).expect("there's a nearest").2;
        assert!(off < 0.05, "{through:?} is {off} away");
        assert!(near(path.segments[1].end().expect("it ends"), Point::new(40.0, 0.0)));
    }
    let mut tilted = PathData::parse("M0 0 A20 10 30 0 1 30 5");
    tilted.bend_arc(1, Point::new(12.0, -14.0));
    assert!(tilted.nearest(Point::new(12.0, -14.0)).expect("there's a nearest").2 < 0.05);
    let Segment::Arc { radii, rotation, .. } = tilted.segments[1] else { panic!("still an arc") };
    assert!((radii.y / radii.x - 0.5).abs() < 1e-6 && rotation == 30.0, "keeping its tilt and how squashed it is");
}

#[test]
fn smooth_points_stay_smooth_as_a_handle_moves() {
    let mut path = PathData::parse("M0 0 L10 10 L20 0");
    path.smooth(1);
    assert!(path.is_smooth(1));
    path.move_handle(Handle { segment: 2, side: Side::Leaving }, Point::new(12.0, 20.0), true);
    assert!(path.is_smooth(1), "the other handle swung round");
    path.move_handle(Handle { segment: 2, side: Side::Leaving }, Point::new(18.0, 12.0), false);
    assert!(!path.is_smooth(1));
    path.sharpen(1);
    assert!(path.handles_at(1).iter().all(|(_, place)| near(*place, Point::new(10.0, 10.0))));
}

#[test]
fn moving_a_point_takes_its_handles_along() {
    let mut path = PathData::parse("M0 0 C0 10 10 10 10 0 C10 -10 20 -10 20 0");
    path.move_anchors(&BTreeSet::from([1]), Vec2::new(1.0, 2.0));
    assert_eq!(path.write(), "M0 0 C0 10 11 12 11 2 C11 -8 20 -10 20 0");
}

#[test]
fn deleting_points_joins_what_is_left() {
    let mut path = PathData::parse("M0 0 L10 0 L10 10 L0 10 Z");
    path.delete_anchors(&BTreeSet::from([0]));
    assert_eq!(path.write(), "M10 0 L10 10 L0 10 Z");
    path.delete_anchors(&BTreeSet::from([0, 1]));
    assert!(path.segments.is_empty(), "one point is nothing");
    let mut curve = PathData::parse("M0 0 C0 10 10 10 10 0 C10 -10 20 -10 20 0");
    curve.delete_anchors(&BTreeSet::from([1]));
    assert_eq!(curve.write(), "M0 0 C0 10 20 -10 20 0");
}

#[test]
fn a_hand_drawn_trail_becomes_a_few_curves_close_to_it() {
    let trail: Vec<Point> =
        (0..200).map(|step| f64::from(step) * 0.5).map(|x| Point::new(x, (x / 10.0).sin() * 20.0)).collect();
    let path = through_trail(&trail, 0.5);
    assert!(path.segments.len() < 40, "{}", path.segments.len());
    let bez = path.to_bez();
    let furthest = trail
        .iter()
        .map(|point| bez.segments().map(|it| it.nearest(*point, 1e-6).distance_sq).fold(f64::MAX, f64::min).sqrt())
        .fold(0.0, f64::max);
    assert!(furthest < 2.0, "{furthest}");
    assert!(bez.bounding_box().width() > 99.0);
    assert!(through_trail(&[], 1.0).segments.is_empty());
}
