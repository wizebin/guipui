use std::sync::Arc;

use kurbo::{Affine, Point, Rect, Size};

use crate::document::Document;
use crate::style::{own, set};
use crate::values::{Ink, length, number, transform, write_transform};
use crate::xml::{Element, Node};

const LONGEST_CHAIN: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub offset: f64,
    pub ink: Ink,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sweep {
    Linear { from: Point, to: Point },
    Radial { center: Point, radius: f64, focus: Point },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub sweep: Sweep,
    pub stops: Vec<Stop>,
    pub in_user_space: bool,
    pub transform: Affine,
    pub spread: Option<String>,
}

impl Gradient {
    pub fn linear(from: Ink, to: Ink) -> Gradient {
        Gradient {
            sweep: Sweep::Linear { from: Point::new(0.0, 0.0), to: Point::new(1.0, 0.0) },
            stops: vec![Stop { offset: 0.0, ink: from }, Stop { offset: 1.0, ink: to }],
            in_user_space: false,
            transform: Affine::IDENTITY,
            spread: None,
        }
    }

    pub fn switched(&self, radial: bool) -> Gradient {
        let sweep = match radial {
            true => Sweep::Radial { center: Point::new(0.5, 0.5), radius: 0.5, focus: Point::new(0.5, 0.5) },
            false => Sweep::Linear { from: Point::new(0.0, 0.0), to: Point::new(1.0, 0.0) },
        };
        Gradient { sweep, in_user_space: false, transform: Affine::IDENTITY, ..self.clone() }
    }

    pub fn is_radial(&self) -> bool {
        matches!(self.sweep, Sweep::Radial { .. })
    }

    pub fn placement(&self, bounds: Rect) -> Affine {
        let unit = Affine::new([bounds.width(), 0.0, 0.0, bounds.height(), bounds.x0, bounds.y0]);
        if self.in_user_space { self.transform } else { unit * self.transform }
    }

    pub fn ink_at(&self, offset: f64) -> Ink {
        let after = self.stops.iter().position(|stop| stop.offset >= offset);
        match (after, self.stops.last()) {
            (_, None) => Ink::BLACK,
            (None, Some(last)) => last.ink,
            (Some(0), _) => self.stops[0].ink,
            (Some(after), _) => {
                let (start, end) = (self.stops[after - 1], self.stops[after]);
                let along = (offset - start.offset) / (end.offset - start.offset).max(1e-9);
                let blend =
                    |from: u8, to: u8| (f64::from(from) + (f64::from(to) - f64::from(from)) * along).round() as u8;
                Ink {
                    red: blend(start.ink.red, end.ink.red),
                    green: blend(start.ink.green, end.ink.green),
                    blue: blend(start.ink.blue, end.ink.blue),
                    alpha: start.ink.alpha + (end.ink.alpha - start.ink.alpha) * along,
                }
            }
        }
    }
}

fn read_stop(document: &Document, stop: &Element) -> Stop {
    let look = |name: &str| own(&document.sheets, stop, name);
    let ink = look("stop-color").and_then(|color| Ink::parse(&color)).unwrap_or(Ink::BLACK);
    let opacity = look("stop-opacity").and_then(|opacity| length(&opacity, 1.0)).unwrap_or(1.0).clamp(0.0, 1.0);
    let offset = stop.get("offset").and_then(|offset| length(offset, 1.0)).unwrap_or(0.0).clamp(0.0, 1.0);
    Stop { offset, ink: Ink { alpha: ink.alpha * opacity, ..ink } }
}

pub fn read(document: &Document, id: &str) -> Option<Gradient> {
    let mut chain: Vec<Arc<Element>> = Vec::new();
    let mut next = document.by_id(id);
    while let Some(element) = next.filter(|_| chain.len() < LONGEST_CHAIN) {
        if !matches!(element.tag(), "linearGradient" | "radialGradient") {
            break;
        }
        let href = element.href().and_then(|href| href.strip_prefix('#')).map(str::to_owned);
        chain.push(element);
        next = href.and_then(|href| document.by_id(&href));
    }
    let radial = chain.first()?.tag() == "radialGradient";
    let look = |name: &str| chain.iter().find_map(|element| element.get(name));
    let in_user_space = look("gradientUnits") == Some("userSpaceOnUse");
    let page = if in_user_space { document.page().size() } else { Size::new(1.0, 1.0) };
    let given =
        |name: &str, whole: f64, usual: f64| look(name).and_then(|value| length(value, whole)).unwrap_or(usual * whole);
    let sweep = match radial {
        false => Sweep::Linear {
            from: Point::new(given("x1", page.width, 0.0), given("y1", page.height, 0.0)),
            to: Point::new(given("x2", page.width, 1.0), given("y2", page.height, 0.0)),
        },
        true => {
            let center = Point::new(given("cx", page.width, 0.5), given("cy", page.height, 0.5));
            let diagonal = page.width.hypot(page.height) / 2.0_f64.sqrt();
            let focus =
                |name: &str, whole: f64, usual: f64| look(name).and_then(|value| length(value, whole)).unwrap_or(usual);
            Sweep::Radial {
                center,
                radius: given("r", diagonal, 0.5),
                focus: Point::new(focus("fx", page.width, center.x), focus("fy", page.height, center.y)),
            }
        }
    };
    let holder = chain.iter().find(|element| element.elements().any(|child| child.tag() == "stop"));
    let stops = holder.into_iter().flat_map(|holder| holder.elements().filter(|child| child.tag() == "stop"));
    let mut stops: Vec<Stop> = stops.map(|stop| read_stop(document, stop)).collect();
    for index in 1..stops.len() {
        stops[index].offset = stops[index].offset.max(stops[index - 1].offset);
    }
    Some(Gradient {
        sweep,
        stops,
        in_user_space,
        transform: look("gradientTransform").map_or(Affine::IDENTITY, transform),
        spread: look("spreadMethod").map(str::to_owned),
    })
}

pub fn write(document: &Document, element: &mut Element, gradient: &Gradient) {
    let prefix = if element.name.starts_with("svg:") { "svg:" } else { "" };
    let tag = if gradient.is_radial() { "radialGradient" } else { "linearGradient" };
    element.name = format!("{prefix}{tag}").into();
    let places: Vec<(&str, f64)> = match gradient.sweep {
        Sweep::Linear { from, to } => vec![("x1", from.x), ("y1", from.y), ("x2", to.x), ("y2", to.y)],
        Sweep::Radial { center, radius, focus } => {
            let mut places = vec![("cx", center.x), ("cy", center.y), ("r", radius)];
            if focus != center {
                places.extend([("fx", focus.x), ("fy", focus.y)]);
            }
            places
        }
    };
    for name in ["x1", "y1", "x2", "y2", "cx", "cy", "r", "fx", "fy", "href", "xlink:href"] {
        if !places.iter().any(|(kept, _)| *kept == name) {
            element.unset(name);
        }
    }
    places.iter().for_each(|(name, value)| element.set(name, &number(*value)));
    element.set("gradientUnits", if gradient.in_user_space { "userSpaceOnUse" } else { "objectBoundingBox" });
    match write_transform(gradient.transform) {
        Some(written) => element.set("gradientTransform", &written),
        None => element.unset("gradientTransform"),
    }
    match &gradient.spread {
        Some(spread) => element.set("spreadMethod", spread),
        None => element.unset("spreadMethod"),
    }
    let is_stop = |node: &Node| node.element().is_some_and(|child| child.tag() == "stop");
    let mut old = element.children.iter().filter(|node| is_stop(node)).filter_map(Node::element).cloned();
    let stops: Vec<Node> = gradient
        .stops
        .iter()
        .map(|stop| {
            let mut written = old.next().map_or_else(|| Element::new(&format!("{prefix}stop")), |old| (*old).clone());
            if read_stop(document, &written) != *stop || written.get("offset").is_none() {
                written.set("offset", &number(stop.offset));
                set(&document.sheets, &mut written, "stop-color", Some(&stop.ink.hex()));
                let opacity = number(stop.ink.alpha);
                set(&document.sheets, &mut written, "stop-opacity", (stop.ink.alpha < 1.0).then_some(&opacity));
            }
            Node::Element(Arc::new(written))
        })
        .collect();
    let first = element.children.iter().position(is_stop);
    element.children.retain(|node| !is_stop(node) && !node.is_blank());
    let at = first.unwrap_or(0).min(element.children.len());
    element.children.splice(at..at, stops);
}
