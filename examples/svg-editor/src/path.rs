use std::collections::BTreeSet;
use std::f64::consts::PI;

use kurbo::{
    Affine, Arc, BezPath, CubicBez, Ellipse, ParamCurve, ParamCurveNearest, PathEl, PathSeg, Point, SvgArc, Vec2,
};
use svgtypes::{PathParser, PathSegment};

use crate::values::number;

const CURVE_ERROR: f64 = 0.01;
const TOGETHER: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(Point),
    Line(Point),
    Quad { control: Point, to: Point },
    Cubic { first: Point, second: Point, to: Point },
    Arc { radii: Vec2, rotation: f64, large: bool, sweep: bool, to: Point },
    Close,
}

impl Segment {
    pub fn end(&self) -> Option<Point> {
        match self {
            Segment::Move(to)
            | Segment::Line(to)
            | Segment::Quad { to, .. }
            | Segment::Cubic { to, .. }
            | Segment::Arc { to, .. } => Some(*to),
            Segment::Close => None,
        }
    }

    fn end_mut(&mut self) -> Option<&mut Point> {
        match self {
            Segment::Move(to)
            | Segment::Line(to)
            | Segment::Quad { to, .. }
            | Segment::Cubic { to, .. }
            | Segment::Arc { to, .. } => Some(to),
            Segment::Close => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SegmentKind {
    Line,
    Curve,
    Arc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Leaving,
    Arriving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Handle {
    pub segment: usize,
    pub side: Side,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathData {
    pub segments: Vec<Segment>,
}

fn arc_of(from: Point, radii: Vec2, rotation: f64, large: bool, sweep: bool, to: Point) -> Option<Arc> {
    let arc = SvgArc { from, to, radii, x_rotation: rotation.to_radians(), large_arc: large, sweep };
    (!arc.is_straight_line()).then(|| Arc::from_svg_arc(&arc)).flatten()
}

fn point_on(arc: &Arc, angle: f64) -> Point {
    let around = Vec2::new(arc.radii.x * angle.cos(), arc.radii.y * angle.sin());
    arc.center + (Affine::rotate(arc.x_rotation) * around.to_point()).to_vec2()
}

impl PathData {
    /// Keeps what comes before the first mistake, as SVG asks.
    pub fn parse(text: &str) -> PathData {
        let mut segments: Vec<Segment> = Vec::new();
        let (mut at, mut start) = (Point::ZERO, Point::ZERO);
        for parsed in PathParser::from(text) {
            let Ok(parsed) = parsed else { break };
            let base = if parsed.is_abs() { Vec2::ZERO } else { at.to_vec2() };
            let place = |x: f64, y: f64| Point::new(x, y) + base;
            let last = segments.last().copied();
            if matches!(last, Some(Segment::Close)) && !matches!(parsed, PathSegment::MoveTo { .. }) {
                if matches!(parsed, PathSegment::ClosePath { .. }) {
                    continue;
                }
                segments.push(Segment::Move(start));
            }
            let segment = match parsed {
                PathSegment::MoveTo { x, y, .. } => Segment::Move(place(x, y)),
                PathSegment::LineTo { x, y, .. } => Segment::Line(place(x, y)),
                PathSegment::HorizontalLineTo { x, .. } => Segment::Line(Point::new(x + base.x, at.y)),
                PathSegment::VerticalLineTo { y, .. } => Segment::Line(Point::new(at.x, y + base.y)),
                PathSegment::CurveTo { x1, y1, x2, y2, x, y, .. } => {
                    Segment::Cubic { first: place(x1, y1), second: place(x2, y2), to: place(x, y) }
                }
                PathSegment::SmoothCurveTo { x2, y2, x, y, .. } => {
                    let first = match last {
                        Some(Segment::Cubic { second, .. }) => at + (at - second),
                        _ => at,
                    };
                    Segment::Cubic { first, second: place(x2, y2), to: place(x, y) }
                }
                PathSegment::Quadratic { x1, y1, x, y, .. } => {
                    Segment::Quad { control: place(x1, y1), to: place(x, y) }
                }
                PathSegment::SmoothQuadratic { x, y, .. } => {
                    let control = match last {
                        Some(Segment::Quad { control, .. }) => at + (at - control),
                        _ => at,
                    };
                    Segment::Quad { control, to: place(x, y) }
                }
                PathSegment::EllipticalArc { rx, ry, x_axis_rotation, large_arc, sweep, x, y, .. } => Segment::Arc {
                    radii: Vec2::new(rx.abs(), ry.abs()),
                    rotation: x_axis_rotation,
                    large: large_arc,
                    sweep,
                    to: place(x, y),
                },
                PathSegment::ClosePath { .. } => Segment::Close,
            };
            at = segment.end().unwrap_or(start);
            if !at.is_finite() {
                break;
            }
            if matches!(segment, Segment::Move(_)) {
                start = at;
            }
            segments.push(segment);
        }
        PathData { segments }
    }

    pub fn polygon(points: &[Point], closed: bool) -> PathData {
        let mut segments: Vec<Segment> = points.iter().map(|point| Segment::Line(*point)).collect();
        if let Some(first) = points.first() {
            segments[0] = Segment::Move(*first);
        }
        if closed && points.len() > 1 {
            segments.push(Segment::Close);
        }
        PathData { segments }
    }

    pub fn from_bez(bez: &BezPath) -> PathData {
        let segments = bez.elements().iter().map(|element| match *element {
            PathEl::MoveTo(to) => Segment::Move(to),
            PathEl::LineTo(to) => Segment::Line(to),
            PathEl::QuadTo(control, to) => Segment::Quad { control, to },
            PathEl::CurveTo(first, second, to) => Segment::Cubic { first, second, to },
            PathEl::ClosePath => Segment::Close,
        });
        PathData { segments: segments.collect() }
    }

    pub fn write(&self) -> String {
        let pair = |point: &Point| format!("{} {}", number(point.x), number(point.y));
        let words: Vec<String> = self
            .segments
            .iter()
            .map(|segment| match segment {
                Segment::Move(to) => format!("M{}", pair(to)),
                Segment::Line(to) => format!("L{}", pair(to)),
                Segment::Quad { control, to } => format!("Q{} {}", pair(control), pair(to)),
                Segment::Cubic { first, second, to } => format!("C{} {} {}", pair(first), pair(second), pair(to)),
                Segment::Arc { radii, rotation, large, sweep, to } => format!(
                    "A{} {} {} {} {} {}",
                    number(radii.x),
                    number(radii.y),
                    number(*rotation),
                    u8::from(*large),
                    u8::from(*sweep),
                    pair(to)
                ),
                Segment::Close => "Z".to_owned(),
            })
            .collect();
        words.join(" ")
    }

    pub fn to_bez(&self) -> BezPath {
        let mut bez = BezPath::new();
        for (index, segment) in self.segments.iter().enumerate() {
            if bez.elements().is_empty() && !matches!(segment, Segment::Move(_)) {
                continue;
            }
            match *segment {
                Segment::Move(to) => bez.move_to(to),
                Segment::Line(to) => bez.line_to(to),
                Segment::Quad { control, to } => bez.quad_to(control, to),
                Segment::Cubic { first, second, to } => bez.curve_to(first, second, to),
                Segment::Arc { radii, rotation, large, sweep, to } => {
                    match arc_of(self.start_of(index), radii, rotation, large, sweep, to) {
                        Some(arc) => {
                            arc.append_iter(CURVE_ERROR).for_each(|element| bez.push(element));
                            if let Some(PathEl::CurveTo(_, _, end)) = bez.elements_mut().last_mut() {
                                *end = to;
                            }
                        }
                        None => bez.line_to(to),
                    }
                }
                Segment::Close => bez.close_path(),
            }
        }
        bez
    }

    pub fn transformed(&self, affine: Affine) -> PathData {
        let mirrored = affine.determinant() < 0.0;
        let segments = self.segments.iter().map(|segment| match *segment {
            Segment::Move(to) => Segment::Move(affine * to),
            Segment::Line(to) => Segment::Line(affine * to),
            Segment::Quad { control, to } => Segment::Quad { control: affine * control, to: affine * to },
            Segment::Cubic { first, second, to } => {
                Segment::Cubic { first: affine * first, second: affine * second, to: affine * to }
            }
            Segment::Arc { radii, rotation, large, sweep, to } => {
                let turned = affine * Ellipse::new(Point::ZERO, radii, rotation.to_radians());
                let plain = affine.as_coeffs()[1] == 0.0 && affine.as_coeffs()[2] == 0.0 && rotation == 0.0;
                let (radii, rotation) = match plain {
                    true => {
                        (Vec2::new(radii.x * affine.as_coeffs()[0].abs(), radii.y * affine.as_coeffs()[3].abs()), 0.0)
                    }
                    false => (turned.radii_and_rotation().0, turned.radii_and_rotation().1.to_degrees()),
                };
                Segment::Arc { radii, rotation, large, sweep: sweep != mirrored, to: affine * to }
            }
            Segment::Close => Segment::Close,
        });
        PathData { segments: segments.collect() }
    }

    fn opening(&self, segment: usize) -> usize {
        let before = &self.segments[..=segment.min(self.segments.len().saturating_sub(1))];
        before.iter().rposition(|segment| matches!(segment, Segment::Move(_))).unwrap_or(0)
    }

    fn closing(&self, segment: usize) -> Option<usize> {
        let after = self.segments.iter().enumerate().skip(segment + 1);
        after
            .take_while(|(_, segment)| !matches!(segment, Segment::Move(_)))
            .find(|(_, segment)| matches!(segment, Segment::Close))
            .map(|(index, _)| index)
    }

    pub fn start_of(&self, segment: usize) -> Point {
        let before = segment.checked_sub(1).and_then(|before| self.segments.get(before));
        match before {
            Some(before) => {
                before.end().or_else(|| self.segments[self.opening(segment - 1)].end()).unwrap_or(Point::ZERO)
            }
            None => Point::ZERO,
        }
    }

    fn twin(&self, opening: usize) -> Option<usize> {
        let last = self.closing(opening)?.checked_sub(1).filter(|last| *last > opening)?;
        let (start, end) = (self.segments[opening].end()?, self.segments[last].end()?);
        ((start - end).hypot() < TOGETHER).then_some(last)
    }

    pub fn anchors(&self) -> Vec<(usize, Point)> {
        let twins: Vec<usize> = (0..self.segments.len())
            .filter(|index| matches!(self.segments[*index], Segment::Move(_)))
            .filter_map(|opening| self.twin(opening))
            .collect();
        let ends = self.segments.iter().enumerate();
        ends.filter(|(index, _)| !twins.contains(index)).filter_map(|(index, it)| Some((index, it.end()?))).collect()
    }

    pub fn around(&self, anchor: usize) -> (Option<usize>, Option<usize>) {
        let arriving = match self.segments.get(anchor) {
            Some(Segment::Move(_)) => self.twin(anchor).or_else(|| self.closing(anchor)),
            Some(_) => Some(anchor),
            None => None,
        };
        let leaving = Some(anchor + 1)
            .filter(|next| matches!(self.segments.get(*next), Some(segment) if !matches!(segment, Segment::Move(_))));
        (arriving, leaving)
    }

    pub fn handle(&self, handle: Handle) -> Option<Point> {
        match (self.segments.get(handle.segment)?, handle.side) {
            (Segment::Quad { control, .. }, _) => Some(*control),
            (Segment::Cubic { first, .. }, Side::Leaving) => Some(*first),
            (Segment::Cubic { second, .. }, Side::Arriving) => Some(*second),
            _ => None,
        }
    }

    fn put_handle(&mut self, handle: Handle, place: Point) {
        match (self.segments.get_mut(handle.segment), handle.side) {
            (Some(Segment::Quad { control, .. }), _) => *control = place,
            (Some(Segment::Cubic { first, .. }), Side::Leaving) => *first = place,
            (Some(Segment::Cubic { second, .. }), Side::Arriving) => *second = place,
            _ => {}
        }
    }

    pub fn handles_at(&self, anchor: usize) -> Vec<(Handle, Point)> {
        let (arriving, leaving) = self.around(anchor);
        let sides = [(arriving, Side::Arriving), (leaving, Side::Leaving)];
        sides
            .into_iter()
            .filter_map(|(segment, side)| {
                let handle = Handle { segment: segment?, side };
                Some((handle, self.handle(handle)?))
            })
            .collect()
    }

    pub fn anchor_of(&self, handle: Handle) -> usize {
        match handle.side {
            Side::Leaving => handle.segment.saturating_sub(1),
            Side::Arriving => {
                let opening = self.opening(handle.segment);
                if self.twin(opening) == Some(handle.segment) { opening } else { handle.segment }
            }
        }
    }

    pub fn move_anchors(&mut self, anchors: &BTreeSet<usize>, by: Vec2) {
        let mut handles: BTreeSet<Handle> = BTreeSet::new();
        let mut ends: BTreeSet<usize> = anchors.clone();
        for anchor in anchors {
            for (handle, _) in self.handles_at(*anchor) {
                // A quadratic's one handle belongs to both ends, so it follows only when both move.
                let quad = matches!(self.segments[handle.segment], Segment::Quad { .. });
                let other = match handle.side {
                    Side::Leaving => self.anchor_of(Handle { side: Side::Arriving, ..handle }),
                    Side::Arriving => handle.segment.saturating_sub(1),
                };
                if quad && !anchors.contains(&other) {
                    continue;
                }
                handles.insert(if quad { Handle { side: Side::Leaving, ..handle } } else { handle });
            }
            if matches!(self.segments.get(*anchor), Some(Segment::Move(_))) {
                ends.extend(self.twin(*anchor));
            }
        }
        for handle in handles {
            if let Some(place) = self.handle(handle) {
                self.put_handle(handle, place + by);
            }
        }
        for end in ends {
            if let Some(place) = self.segments.get_mut(end).and_then(Segment::end_mut) {
                *place += by;
            }
        }
    }

    pub fn move_handle(&mut self, handle: Handle, to: Point, smooth: bool) {
        let anchor = self.anchor_of(handle);
        self.put_handle(handle, to);
        if !smooth {
            return;
        }
        let Some(middle) = self.segments.get(anchor).and_then(Segment::end) else { return };
        let opposite = self.handles_at(anchor).into_iter().find(|(other, _)| other.side != handle.side);
        let away = middle - to;
        if let Some((other, place)) = opposite
            && other.segment != handle.segment
            && away.hypot() > TOGETHER
        {
            self.put_handle(other, middle + away.normalize() * (place - middle).hypot());
        }
    }

    pub fn is_smooth(&self, anchor: usize) -> bool {
        let Some(middle) = self.segments.get(anchor).and_then(Segment::end) else { return false };
        let [(_, before), (_, after)] = self.handles_at(anchor)[..] else { return false };
        let (back, forward) = (before - middle, after - middle);
        let lengths = back.hypot() * forward.hypot();
        lengths > TOGETHER && back.dot(forward) / lengths < -0.9999
    }

    pub fn smooth(&mut self, anchor: usize) {
        let (arriving, leaving) = self.around(anchor);
        let Some(middle) = self.segments.get(anchor).and_then(Segment::end) else { return };
        let before = arriving.map(|segment| self.start_of(segment));
        let after = leaving.and_then(|segment| self.finish_of(segment));
        let (Some(before), Some(after)) = (before, after) else { return };
        let along = after - before;
        if along.hypot() < TOGETHER {
            return;
        }
        let along = along.normalize();
        if let Some(leaving) = self.make_cubic(leaving.unwrap_or(anchor)) {
            let reach = (after - middle).hypot() / 3.0;
            self.put_handle(Handle { segment: leaving.0, side: Side::Leaving }, middle + along * reach);
        }
        if let Some(arriving) = self.around(anchor).0.and_then(|segment| self.make_cubic(segment)) {
            let reach = (middle - before).hypot() / 3.0;
            self.put_handle(Handle { segment: arriving.1, side: Side::Arriving }, middle - along * reach);
        }
    }

    pub fn sharpen(&mut self, anchor: usize) {
        let Some(middle) = self.segments.get(anchor).and_then(Segment::end) else { return };
        for (handle, _) in self.handles_at(anchor) {
            if self.make_cubic(handle.segment).is_some() {
                self.put_handle(handle, middle);
            }
        }
    }

    pub fn finish_of(&self, segment: usize) -> Option<Point> {
        self.segments.get(segment)?.end().or_else(|| self.segments[self.opening(segment)].end())
    }

    fn draw_out(&mut self, segment: usize) -> usize {
        if matches!(self.segments.get(segment), Some(Segment::Close))
            && let Some(start) = self.finish_of(segment)
            && (self.start_of(segment) - start).hypot() >= TOGETHER
        {
            self.segments.insert(segment, Segment::Line(start));
        }
        segment
    }

    fn make_cubic(&mut self, segment: usize) -> Option<(usize, usize)> {
        let segment = self.draw_out(segment);
        let from = self.start_of(segment);
        let cubic = |curve: CubicBez| Segment::Cubic { first: curve.p1, second: curve.p2, to: curve.p3 };
        let curves: Vec<Segment> = match *self.segments.get(segment)? {
            Segment::Move(_) | Segment::Close => return None,
            Segment::Cubic { .. } => return Some((segment, segment)),
            Segment::Line(to) => {
                vec![Segment::Cubic { first: from.lerp(to, 1.0 / 3.0), second: from.lerp(to, 2.0 / 3.0), to }]
            }
            Segment::Quad { .. } | Segment::Arc { .. } => {
                self.drawn(segment).iter().map(|piece| cubic(piece.to_cubic())).collect()
            }
        };
        let count = curves.len().max(1);
        self.segments.splice(segment..=segment, curves);
        Some((segment, segment + count - 1))
    }

    pub fn drawn(&self, segment: usize) -> Vec<PathSeg> {
        let from = self.start_of(segment);
        let one = match self.segments.get(segment) {
            None | Some(Segment::Move(_)) => return Vec::new(),
            Some(Segment::Close) => Segment::Line(self.finish_of(segment).unwrap_or(from)),
            Some(other) => *other,
        };
        PathData { segments: vec![Segment::Move(from), one] }.to_bez().segments().collect()
    }

    pub fn nearest(&self, to: Point) -> Option<(usize, f64, f64)> {
        let mut best: Option<(usize, f64, f64)> = None;
        for segment in 0..self.segments.len() {
            let pieces = self.drawn(segment);
            for (place, piece) in pieces.iter().enumerate() {
                let near = piece.nearest(to, 1e-3);
                let distance = near.distance_sq.sqrt();
                if best.is_none_or(|(_, _, least)| distance < least) {
                    best = Some((segment, (place as f64 + near.t) / pieces.len() as f64, distance));
                }
            }
        }
        best
    }

    pub fn split(&mut self, segment: usize, along: f64) -> Option<usize> {
        let segment = self.draw_out(segment);
        let from = self.start_of(segment);
        let along = along.clamp(0.0, 1.0);
        let halves = match *self.segments.get(segment)? {
            Segment::Move(_) | Segment::Close => return None,
            Segment::Line(to) => vec![Segment::Line(from.lerp(to, along)), Segment::Line(to)],
            Segment::Arc { radii, rotation, large, sweep, to } => {
                match arc_of(from, radii, rotation, large, sweep, to) {
                    None => vec![Segment::Line(from.lerp(to, along)), Segment::Line(to)],
                    Some(arc) => {
                        let middle = point_on(&arc, arc.start_angle + arc.sweep_angle * along);
                        let turn = arc.sweep_angle.abs();
                        let half = |turn: f64, to: Point| Segment::Arc {
                            radii: arc.radii,
                            rotation,
                            large: turn > PI,
                            sweep,
                            to,
                        };
                        vec![half(turn * along, middle), half(turn * (1.0 - along), to)]
                    }
                }
            }
            Segment::Quad { .. } | Segment::Cubic { .. } => {
                let curve = *self.drawn(segment).first()?;
                let halves = [curve.subsegment(0.0..along), curve.subsegment(along..1.0)];
                PathData::from_bez(&BezPath::from_path_segments(halves.into_iter())).segments.split_off(1)
            }
        };
        self.segments.splice(segment..=segment, halves);
        Some(segment)
    }

    pub fn delete_anchors(&mut self, anchors: &BTreeSet<usize>) {
        for anchor in anchors.iter().rev() {
            self.delete_anchor(*anchor);
        }
        self.drop_stubs();
    }

    fn delete_anchor(&mut self, anchor: usize) {
        match self.segments.get(anchor).copied() {
            Some(Segment::Move(_)) => {
                let twin = self.twin(anchor);
                match self.segments.get(anchor + 1).and_then(Segment::end) {
                    Some(next) if !matches!(self.segments[anchor + 1], Segment::Move(_)) => {
                        if let Some(twin) = twin.filter(|twin| *twin > anchor + 1) {
                            let joined = self.joined(twin, anchor + 1, next);
                            self.segments[twin] = joined;
                        }
                        self.segments[anchor + 1] = Segment::Move(next);
                        self.segments.remove(anchor);
                    }
                    _ => {
                        self.segments.remove(anchor);
                    }
                }
            }
            Some(Segment::Close) | None => {}
            Some(_) => {
                let next = self.segments.get(anchor + 1).and_then(Segment::end);
                if let Some(next) = next.filter(|_| !matches!(self.segments[anchor + 1], Segment::Move(_))) {
                    self.segments[anchor + 1] = self.joined(anchor, anchor + 1, next);
                }
                self.segments.remove(anchor);
            }
        }
    }

    fn joined(&self, before: usize, after: usize, to: Point) -> Segment {
        let (from, middle) = (self.start_of(before), self.start_of(after));
        match (self.segments[before], self.segments[after]) {
            (Segment::Line(_), Segment::Line(_)) => Segment::Line(to),
            (arc @ Segment::Arc { .. }, Segment::Line(_))
            | (Segment::Line(_) | Segment::Arc { .. }, arc @ Segment::Arc { .. }) => {
                let Segment::Arc { radii, rotation, large, sweep, .. } = arc else { return Segment::Line(to) };
                Segment::Arc { radii, rotation, large, sweep, to }
            }
            _ => {
                let first = self.handle(Handle { segment: before, side: Side::Leaving });
                let second = self.handle(Handle { segment: after, side: Side::Arriving });
                Segment::Cubic {
                    first: first.unwrap_or_else(|| from.lerp(middle, 1.0 / 3.0)),
                    second: second.unwrap_or_else(|| to.lerp(middle, 1.0 / 3.0)),
                    to,
                }
            }
        }
    }

    fn drop_stubs(&mut self) {
        let segments = std::mem::take(&mut self.segments);
        let mut stretches: Vec<Vec<Segment>> = Vec::new();
        for segment in segments {
            match (segment, stretches.last_mut()) {
                (Segment::Move(_), _) | (_, None) => stretches.push(vec![segment]),
                (_, Some(stretch)) => stretch.push(segment),
            }
        }
        let draws = |stretch: &Vec<Segment>| stretch.iter().filter(|segment| segment.end().is_some()).count() > 1;
        self.segments = stretches.into_iter().filter(draws).flatten().collect();
    }

    pub fn convert(&mut self, segment: usize, kind: SegmentKind) {
        let segment = self.draw_out(segment);
        let from = self.start_of(segment);
        let Some(to) = self.segments.get(segment).and_then(Segment::end) else { return };
        match kind {
            SegmentKind::Line => self.segments[segment] = Segment::Line(to),
            SegmentKind::Curve => {
                self.make_cubic(segment);
            }
            SegmentKind::Arc if matches!(self.segments[segment], Segment::Arc { .. }) => {}
            SegmentKind::Arc => {
                let chord = to - from;
                let bend = self.middle(segment).unwrap_or_else(|| from.midpoint(to));
                let off = (bend - from.midpoint(to)).hypot();
                let bend = if off < chord.hypot() * 0.01 {
                    from.midpoint(to) + Vec2::new(chord.y, -chord.x) * 0.25
                } else {
                    bend
                };
                self.segments[segment] =
                    Segment::Arc { radii: Vec2::new(1.0, 1.0), rotation: 0.0, large: false, sweep: true, to };
                self.bend_arc(segment, bend);
            }
        }
    }

    pub fn middle(&self, segment: usize) -> Option<Point> {
        let from = self.start_of(segment);
        if let Some(Segment::Arc { radii, rotation, large, sweep, to }) = self.segments.get(segment).copied() {
            let arc = arc_of(from, radii, rotation, large, sweep, to);
            return Some(arc.map_or(from.midpoint(to), |arc| point_on(&arc, arc.start_angle + arc.sweep_angle * 0.5)));
        }
        let pieces = self.drawn(segment);
        let piece = pieces.get(pieces.len() / 2)?;
        Some(if pieces.len().is_multiple_of(2) { piece.start() } else { piece.eval(0.5) })
    }

    pub fn bend_arc(&mut self, segment: usize, through: Point) {
        let from = self.start_of(segment);
        let Some(Segment::Arc { radii, rotation, to, .. }) = self.segments.get(segment).copied() else { return };
        let squash = if radii.x > TOGETHER && radii.y > TOGETHER { radii.y / radii.x } else { 1.0 };
        let round = Affine::scale_non_uniform(1.0, 1.0 / squash) * Affine::rotate(-rotation.to_radians());
        let [start, bend, end] = [from, through, to].map(|point| round * point);
        let (chord, reach) = (end - start, bend - start);
        let turn = chord.cross(reach);
        if turn.abs() < TOGETHER * chord.hypot2().max(1.0) {
            return;
        }
        let radius = chord.hypot() * reach.hypot() * (end - bend).hypot() / (2.0 * turn.abs());
        // The angle at the bend is blunt when the arc is the short way round.
        let large = (start - bend).dot(end - bend) > 0.0;
        let radii = Vec2::new(radius, radius * squash);
        self.segments[segment] = Segment::Arc { radii, rotation, large, sweep: turn < 0.0, to };
    }

    pub fn is_closed(&self) -> bool {
        self.segments.iter().any(|segment| matches!(segment, Segment::Close))
    }

    pub fn set_closed(&mut self, closed: bool) {
        self.segments.retain(|segment| !matches!(segment, Segment::Close));
        if !closed {
            return;
        }
        let mut closed: Vec<Segment> = Vec::new();
        for segment in &self.segments {
            if matches!(segment, Segment::Move(_)) && closed.len() > 1 {
                closed.push(Segment::Close);
            }
            closed.push(*segment);
        }
        closed.push(Segment::Close);
        self.segments = closed;
    }

    pub fn as_corners(&self) -> Option<(Vec<Point>, bool)> {
        let straight = self.segments.iter().enumerate().all(|(index, segment)| match segment {
            Segment::Move(_) => index == 0,
            Segment::Line(_) => true,
            Segment::Close => index + 1 == self.segments.len(),
            _ => false,
        });
        straight.then(|| (self.segments.iter().filter_map(Segment::end).collect(), self.is_closed()))
    }
}

pub fn through_trail(trail: &[Point], slack: f64) -> PathData {
    let kept = thinned(trail, slack);
    let Some(first) = kept.first() else { return PathData::default() };
    let mut segments = vec![Segment::Move(*first)];
    for (index, pair) in kept.windows(2).enumerate() {
        let before = if index == 0 { pair[0] } else { kept[index - 1] };
        let after = kept.get(index + 2).copied().unwrap_or(pair[1]);
        let reach = (pair[1] - pair[0]).hypot() / 3.0;
        let toward = |along: Vec2| if along.hypot() > TOGETHER { along.normalize() * reach } else { Vec2::ZERO };
        segments.push(Segment::Cubic {
            first: pair[0] + toward(pair[1] - before),
            second: pair[1] - toward(after - pair[0]),
            to: pair[1],
        });
    }
    PathData { segments }
}

fn thinned(trail: &[Point], slack: f64) -> Vec<Point> {
    let mut kept = vec![false; trail.len()];
    let Some(last) = trail.len().checked_sub(1) else { return Vec::new() };
    (kept[0], kept[last]) = (true, true);
    let mut spans = vec![(0, last)];
    while let Some((start, end)) = spans.pop() {
        let line = kurbo::Line::new(trail[start], trail[end]);
        let distance = |index: &usize| line.nearest(trail[*index], 1e-6).distance_sq;
        let furthest = (start + 1..end).max_by(|one, other| distance(one).total_cmp(&distance(other)));
        if let Some(furthest) = furthest.filter(|index| distance(index) > slack * slack) {
            kept[furthest] = true;
            spans.extend([(start, furthest), (furthest, end)]);
        }
    }
    trail.iter().zip(kept).filter(|(_, kept)| *kept).map(|(point, _)| *point).collect()
}
