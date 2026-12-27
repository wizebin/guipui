use kurbo::{Affine, Point, Rect, Size, Vec2};

use crate::path::{PathData, Segment};
use crate::values::{length, number, points, transform, write_points, write_transform};
use crate::xml::Element;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Group,
    Rect,
    Circle,
    Ellipse,
    Line,
    Polyline,
    Polygon,
    Path,
    Text,
    Image,
    Use,
    Nested,
}

impl Kind {
    pub fn of(element: &Element) -> Option<Kind> {
        Some(match element.tag() {
            "g" | "a" | "switch" => Kind::Group,
            "rect" => Kind::Rect,
            "circle" => Kind::Circle,
            "ellipse" => Kind::Ellipse,
            "line" => Kind::Line,
            "polyline" => Kind::Polyline,
            "polygon" => Kind::Polygon,
            "path" => Kind::Path,
            "text" => Kind::Text,
            "image" => Kind::Image,
            "use" => Kind::Use,
            "svg" => Kind::Nested,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Group => "Group",
            Kind::Rect => "Rectangle",
            Kind::Circle => "Circle",
            Kind::Ellipse => "Ellipse",
            Kind::Line => "Line",
            Kind::Polyline => "Polyline",
            Kind::Polygon => "Polygon",
            Kind::Path => "Path",
            Kind::Text => "Text",
            Kind::Image => "Image",
            Kind::Use => "Instance",
            Kind::Nested => "Nested drawing",
        }
    }

    pub fn needs_measuring(self) -> bool {
        matches!(self, Kind::Text | Kind::Use | Kind::Nested)
    }

    pub fn has_points(self) -> bool {
        matches!(self, Kind::Line | Kind::Polyline | Kind::Polygon | Kind::Path)
    }

    pub fn is_basic(self) -> bool {
        self.has_points() || matches!(self, Kind::Rect | Kind::Circle | Kind::Ellipse)
    }
}

pub fn across(element: &Element, name: &str, page: Size) -> f64 {
    element.get(name).and_then(|value| length(value, page.width)).unwrap_or(0.0)
}

pub fn down(element: &Element, name: &str, page: Size) -> f64 {
    element.get(name).and_then(|value| length(value, page.height)).unwrap_or(0.0)
}

fn radius(element: &Element, page: Size) -> f64 {
    let diagonal = (page.width.hypot(page.height)) / 2.0_f64.sqrt();
    element.get("r").and_then(|value| length(value, diagonal)).unwrap_or(0.0).max(0.0)
}

fn corner(element: &Element, page: Size, size: Size) -> Vec2 {
    let given = |name: &str, whole: f64| {
        element.get(name).filter(|value| *value != "auto").and_then(|value| length(value, whole)).map(|it| it.max(0.0))
    };
    let (wide, tall) = (given("rx", page.width), given("ry", page.height));
    let (wide, tall) = (wide.or(tall).unwrap_or(0.0), tall.or(wide).unwrap_or(0.0));
    Vec2::new(wide.min(size.width / 2.0), tall.min(size.height / 2.0))
}

fn quarter(radii: Vec2, to: Point) -> Segment {
    Segment::Arc { radii, rotation: 0.0, large: false, sweep: true, to }
}

fn rounded(rect: Rect, radii: Vec2) -> PathData {
    let Rect { x0: left, y0: top, x1: right, y1: bottom } = rect;
    if radii.x <= 0.0 || radii.y <= 0.0 {
        let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
        return PathData::polygon(&corners.map(|(x, y)| Point::new(x, y)), true);
    }
    let (wide, tall) = (radii.x, radii.y);
    PathData {
        segments: vec![
            Segment::Move(Point::new(left + wide, top)),
            Segment::Line(Point::new(right - wide, top)),
            quarter(radii, Point::new(right, top + tall)),
            Segment::Line(Point::new(right, bottom - tall)),
            quarter(radii, Point::new(right - wide, bottom)),
            Segment::Line(Point::new(left + wide, bottom)),
            quarter(radii, Point::new(left, bottom - tall)),
            Segment::Line(Point::new(left, top + tall)),
            quarter(radii, Point::new(left + wide, top)),
            Segment::Close,
        ],
    }
}

fn oval(center: Point, radii: Vec2) -> PathData {
    let east = center + Vec2::new(radii.x, 0.0);
    let arcs = [(0.0, radii.y), (-radii.x, 0.0), (0.0, -radii.y), (radii.x, 0.0)];
    let mut segments = vec![Segment::Move(east)];
    segments.extend(arcs.map(|(x, y)| quarter(radii, center + Vec2::new(x, y))));
    segments.push(Segment::Close);
    PathData { segments }
}

pub fn outline(element: &Element, page: Size) -> Option<PathData> {
    let place = |x: &str, y: &str| Point::new(across(element, x, page), down(element, y, page));
    Some(match Kind::of(element)? {
        Kind::Rect | Kind::Image => {
            let size = Size::new(across(element, "width", page), down(element, "height", page));
            if size.width <= 0.0 || size.height <= 0.0 {
                return None;
            }
            rounded(Rect::from_origin_size(place("x", "y"), size), corner(element, page, size))
        }
        Kind::Circle => {
            let radius = radius(element, page);
            oval(place("cx", "cy"), Vec2::new(radius, radius))
        }
        Kind::Ellipse => {
            let radii = Vec2::new(across(element, "rx", page), down(element, "ry", page));
            oval(place("cx", "cy"), radii)
        }
        Kind::Line => PathData::polygon(&[place("x1", "y1"), place("x2", "y2")], false),
        Kind::Polyline => PathData::polygon(&points(element.get("points").unwrap_or_default()), false),
        Kind::Polygon => PathData::polygon(&points(element.get("points").unwrap_or_default()), true),
        Kind::Path => PathData::parse(element.get("d").unwrap_or_default()),
        Kind::Group | Kind::Text | Kind::Use | Kind::Nested => return None,
    })
}

const BASICS: [&str; 14] = ["x", "y", "width", "height", "rx", "ry", "cx", "cy", "r", "x1", "y1", "x2", "y2", "points"];

fn reshape(element: &mut Element, tag: &str, attributes: &[(&str, String)]) {
    let prefix = if element.name.starts_with("svg:") { "svg:" } else { "" };
    element.name = format!("{prefix}{tag}").into();
    for name in BASICS.iter().chain(&["d"]) {
        if !attributes.iter().any(|(kept, _)| kept == name) {
            element.unset(name);
        }
    }
    for (name, value) in attributes {
        element.set(name, value);
    }
}

pub fn make_path(element: &mut Element, data: &PathData) {
    reshape(element, "path", &[("d", data.write())]);
}

pub fn write_outline(element: &mut Element, data: &PathData) {
    let pair = |name: &str, x: f64| (name.to_owned(), number(x));
    match (Kind::of(element), data.as_corners()) {
        (Some(Kind::Line), Some((corners, false))) if corners.len() == 2 => {
            let ends = [
                pair("x1", corners[0].x),
                pair("y1", corners[0].y),
                pair("x2", corners[1].x),
                pair("y2", corners[1].y),
            ];
            ends.iter().for_each(|(name, value)| element.set(name, value));
        }
        (Some(Kind::Polygon), Some((corners, true))) | (Some(Kind::Polyline), Some((corners, false))) => {
            element.set("points", &write_points(&corners));
        }
        _ => make_path(element, data),
    }
}

fn is_upright(affine: Affine) -> bool {
    let [_, across_down, down_across, ..] = affine.as_coeffs();
    across_down.abs() < 1e-9 && down_across.abs() < 1e-9
}

/// Rewrites a shape's own numbers so it draws as if `by` had been applied to it. False if they can't say it.
fn absorb(element: &mut Element, by: Affine, page: Size) -> bool {
    let [wider, _, _, taller, ..] = by.as_coeffs();
    let (wider, taller) = (wider.abs(), taller.abs());
    let Some(kind) = Kind::of(element) else { return false };
    let only_moves = is_upright(by) && (wider - 1.0).abs() < 1e-9 && (taller - 1.0).abs() < 1e-9;
    match kind {
        _ if kind.has_points() => {
            let Some(data) = outline(element, page) else { return false };
            write_outline(element, &data.transformed(by));
            true
        }
        Kind::Rect | Kind::Image if is_upright(by) && (kind == Kind::Rect || only_moves) => {
            let origin = Point::new(across(element, "x", page), down(element, "y", page));
            let size = Size::new(across(element, "width", page), down(element, "height", page));
            let radii = corner(element, page, size);
            let moved = by.transform_rect_bbox(Rect::from_origin_size(origin, size));
            element.set("x", &number(moved.x0));
            element.set("y", &number(moved.y0));
            if !only_moves {
                element.set("width", &number(moved.width()));
                element.set("height", &number(moved.height()));
                if radii.x > 0.0 {
                    element.set("rx", &number(radii.x * wider));
                    element.set("ry", &number(radii.y * taller));
                }
            }
            true
        }
        Kind::Circle | Kind::Ellipse if is_upright(by) => {
            let center = by * Point::new(across(element, "cx", page), down(element, "cy", page));
            let radii = match kind {
                Kind::Circle => Vec2::new(radius(element, page), radius(element, page)),
                _ => Vec2::new(across(element, "rx", page), down(element, "ry", page)),
            };
            let place = [("cx", number(center.x)), ("cy", number(center.y))];
            if only_moves {
                place.iter().for_each(|(name, value)| element.set(name, value));
                return true;
            }
            let radii = Vec2::new(radii.x * wider, radii.y * taller);
            let [x, y] = place;
            if kind == Kind::Circle && (radii.x - radii.y).abs() < 1e-6 {
                reshape(element, "circle", &[x, y, ("r", number(radii.x))]);
            } else {
                reshape(element, "ellipse", &[x, y, ("rx", number(radii.x)), ("ry", number(radii.y))]);
            }
            true
        }
        _ => false,
    }
}

pub fn own_transform(element: &Element) -> Affine {
    element.get("transform").map_or(Affine::IDENTITY, transform)
}

pub fn set_transform(element: &mut Element, affine: Affine) {
    match write_transform(affine) {
        Some(written) => element.set("transform", &written),
        None => element.unset("transform"),
    }
}

pub fn place_in(element: &mut Element, space: Affine) {
    let own = own_transform(element);
    set_transform(element, space * own);
}

pub fn apply(element: &mut Element, by: Affine, freely: bool, page: Size) {
    if !(freely && absorb(element, by, page)) {
        set_transform(element, own_transform(element) * by);
    }
}

pub fn star(center: Point, reach: f64, turn: f64, tips: usize, inner: f64) -> Vec<Point> {
    let count = tips * 2;
    let step = std::f64::consts::TAU / count as f64;
    (0..count)
        .map(|index| {
            let reach = if index % 2 == 0 { reach } else { reach * inner };
            center + Vec2::from_angle(turn + step * index as f64) * reach
        })
        .collect()
}

pub fn regular(center: Point, reach: f64, turn: f64, sides: usize) -> Vec<Point> {
    let step = std::f64::consts::TAU / sides as f64;
    (0..sides).map(|index| center + Vec2::from_angle(turn + step * index as f64) * reach).collect()
}
