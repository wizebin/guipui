use std::sync::Arc;

use kurbo::{Point, Rect, Vec2};

use super::details::{Details, write_details};
use super::painting::{Channel, Coat, coat};
use super::{Outcome, Refusal, Spot, find, positive, put, resolve, sound};
use crate::drawing::Drawing;
use crate::path::PathData;
use crate::shape::{Kind, apply, make_path, outline, regular, star, write_outline};
use crate::style::set;
use crate::values::{inverse, number, write_points};
use crate::xml::{Element, Key};

const MOST_SIDES: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub enum Figure {
    Rectangle { area: Rect, corner: f64 },
    Ellipse { center: Point, radii: Vec2 },
    Line { from: Point, to: Point },
    Triangle { corners: [Point; 3] },
    Polygon { center: Point, radius: f64, sides: usize, turn: f64 },
    Star { center: Point, radius: f64, tips: usize, inner: f64, turn: f64 },
    Path { data: String },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub fill: Option<Coat>,
    pub stroke: Option<Coat>,
    pub stroke_width: Option<f64>,
}

fn sound_point(point: Point, which: &'static str) -> Outcome<Point> {
    sound(point.x, which)?;
    sound(point.y, which)?;
    Ok(point)
}

fn count(sides: usize, least: usize) -> Outcome<usize> {
    if (least..=MOST_SIDES).contains(&sides) { Ok(sides) } else { Err(Refusal::BadNumber("number of points")) }
}

pub fn read_path(data: &str) -> Outcome<PathData> {
    let parsed = PathData::parse(data);
    let whole = svgtypes::PathParser::from(data).all(|segment| segment.is_ok());
    let sound = parsed.segments.iter().filter_map(|segment| segment.end()).all(|end| sound_point(end, "path").is_ok());
    if whole && sound && parsed.segments.len() > 1 { Ok(parsed) } else { Err(Refusal::BadPath) }
}

fn element_for(figure: &Figure) -> Outcome<Element> {
    Ok(match figure {
        Figure::Rectangle { area, corner } => {
            sound_point(area.origin(), "position")?;
            let (width, height) = (positive(area.width(), "width")?, positive(area.height(), "height")?);
            let mut element = Element::new("rect")
                .with("x", number(area.x0))
                .with("y", number(area.y0))
                .with("width", number(width))
                .with("height", number(height));
            if sound(*corner, "corner radius")? > 0.0 {
                element.set("rx", &number(*corner));
            }
            element
        }
        Figure::Ellipse { center, radii } => {
            sound_point(*center, "position")?;
            let (wide, tall) = (positive(radii.x, "radius")?, positive(radii.y, "radius")?);
            let placed = |tag: &str| Element::new(tag).with("cx", number(center.x)).with("cy", number(center.y));
            match (wide - tall).abs() < 1e-9 {
                true => placed("circle").with("r", number(wide)),
                false => placed("ellipse").with("rx", number(wide)).with("ry", number(tall)),
            }
        }
        Figure::Line { from, to } => {
            let (from, to) = (sound_point(*from, "position")?, sound_point(*to, "position")?);
            Element::new("line")
                .with("x1", number(from.x))
                .with("y1", number(from.y))
                .with("x2", number(to.x))
                .with("y2", number(to.y))
        }
        Figure::Triangle { corners } => {
            for corner in corners {
                sound_point(*corner, "position")?;
            }
            Element::new("polygon").with("points", write_points(corners))
        }
        Figure::Polygon { center, radius, sides, turn } => {
            let center = sound_point(*center, "position")?;
            let corners = regular(center, positive(*radius, "radius")?, sound(*turn, "turn")?, count(*sides, 3)?);
            Element::new("polygon").with("points", write_points(&corners))
        }
        Figure::Star { center, radius, tips, inner, turn } => {
            let center = sound_point(*center, "position")?;
            let inner = positive(*inner, "inner radius")?.min(1.0);
            let corners = star(center, positive(*radius, "radius")?, sound(*turn, "turn")?, count(*tips, 2)?, inner);
            Element::new("polygon").with("points", write_points(&corners))
        }
        Figure::Path { data } => Element::new("path").with("d", read_path(data)?.write()),
    })
}

pub fn add_shape(drawing: &mut Drawing, figure: &Figure, look: &Look, details: &Details, spot: Spot) -> Outcome<Key> {
    let mut element = element_for(figure)?;
    let (parent, space, place) = resolve(drawing, spot)?;
    let back = inverse(space).ok_or(Refusal::NoSuchParent(parent))?;
    apply(&mut element, back, true, drawing.page());
    write_details(&mut element, details);
    let key = element.key;
    put(drawing, parent, place, Arc::new(element))?;
    let coats = [(Channel::Fill, &look.fill), (Channel::Stroke, &look.stroke)];
    for (channel, wanted) in coats {
        if let Some(wanted) = wanted {
            coat(drawing, &[key], channel, wanted)?;
        }
    }
    if let Some(width) = look.stroke_width {
        let width = number(sound(width, "outline width")?.max(0.0));
        let sheets = drawing.document().sheets.clone();
        drawing.change(|document| document.edit(key, |element| set(&sheets, element, "stroke-width", Some(&width))));
    }
    Ok(key)
}

pub fn points_of(drawing: &Drawing, key: Key) -> Outcome<PathData> {
    outline(&*find(drawing, key)?, drawing.page()).ok_or(Refusal::Unsuitable("That has no points of its own"))
}

pub fn set_points(drawing: &mut Drawing, key: Key, points: &PathData) -> Outcome<()> {
    let element = find(drawing, key)?;
    if !Kind::of(&element).is_some_and(Kind::is_basic) {
        return Err(Refusal::Unsuitable("That has no points of its own"));
    }
    if points.segments.len() < 2 || points.segments.iter().any(|it| it.end().is_some_and(|end| !end.is_finite())) {
        return Err(Refusal::BadPath);
    }
    drawing.change(|document| document.edit(key, |element| write_outline(element, points)));
    Ok(())
}

pub fn set_path(drawing: &mut Drawing, key: Key, data: &str) -> Outcome<()> {
    let points = read_path(data)?;
    set_points(drawing, key, &points)
}

pub fn convert_to_path(drawing: &mut Drawing, key: Key) -> Outcome<()> {
    let element = find(drawing, key)?;
    if !Kind::of(&element).is_some_and(Kind::is_basic) {
        return Err(Refusal::Unsuitable("Only shapes can become paths"));
    }
    let points = points_of(drawing, key)?;
    drawing.change(|document| document.edit(key, |element| make_path(element, &points)));
    Ok(())
}

pub fn set_number(drawing: &mut Drawing, key: Key, name: &'static str, value: f64) -> Outcome<()> {
    let element = find(drawing, key)?;
    let value = sound(value, name)?;
    let sizes = ["width", "height", "r", "rx", "ry"];
    if sizes.contains(&name) && value < 0.0 {
        return Err(Refusal::BadNumber(name));
    }
    let kind = Kind::of(&element);
    let suits = match name {
        "x" | "y" => matches!(kind, Some(Kind::Rect | Kind::Image | Kind::Text | Kind::Use)),
        "width" | "height" => matches!(kind, Some(Kind::Rect | Kind::Image)),
        "rx" | "ry" => matches!(kind, Some(Kind::Rect | Kind::Ellipse)),
        "r" => kind == Some(Kind::Circle),
        "cx" | "cy" => matches!(kind, Some(Kind::Circle | Kind::Ellipse)),
        "x1" | "y1" | "x2" | "y2" => kind == Some(Kind::Line),
        _ => false,
    };
    if !suits {
        return Err(Refusal::Unsuitable("That kind of shape has no such number"));
    }
    drawing.change(|document| document.edit(key, |element| element.set(name, &number(value))));
    Ok(())
}
