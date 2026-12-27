use std::collections::HashMap;
use std::sync::Arc;

use kurbo::{Affine, BezPath, Line, ParamCurveNearest, PathEl, Point, Rect, Shape, Size, flatten};

use crate::document::Document;
use crate::shape::{Kind, across, down, outline, own_transform};
use crate::style::{own, resolved};
use crate::values::{enlargement, inverse, length};
use crate::xml::{Element, Key};

const FLAT: f64 = 0.25;
const USUAL_FONT_SIZE: f64 = 16.0;

#[derive(Clone, Debug)]
pub struct Item {
    pub key: Key,
    pub parent: Option<usize>,
    pub depth: usize,
    pub kind: Kind,
    pub to_page: Affine,
    pub path: Option<Arc<BezPath>>,
    pub bounds: Option<Rect>,
    pub hidden: bool,
    pub filled: bool,
    pub stroke: f64,
    pub end: usize,
    pub name: Arc<str>,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub items: Vec<Item>,
    places: HashMap<Key, usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Outlines {
    known: HashMap<Key, (Arc<Element>, Option<Arc<BezPath>>)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub bounds: Rect,
    pub to_page: Affine,
}

impl Frame {
    pub fn corners(&self) -> [Point; 4] {
        let Rect { x0: left, y0: top, x1: right, y1: bottom } = self.bounds;
        [(left, top), (right, top), (right, bottom), (left, bottom)].map(|(x, y)| self.to_page * Point::new(x, y))
    }
}

#[derive(Clone, Copy)]
struct Look {
    filled: bool,
    stroked: bool,
    stroke: f64,
    visible: bool,
}

fn grow(bounds: Option<Rect>, by: Rect) -> Option<Rect> {
    Some(bounds.map_or(by, |bounds| bounds.union(by)))
}

fn first_words(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match words.char_indices().nth(32) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words,
    }
}

pub fn name_of(element: &Element, kind: Kind) -> Arc<str> {
    let title = || {
        let title = element.elements().find(|child| child.tag() == "title")?;
        Some(first_words(&title.text())).filter(|title| !title.is_empty())
    };
    let given = title().or_else(|| element.get("inkscape:label").or(element.id()).map(str::to_owned));
    let words = || Some(first_words(&element.text())).filter(|words| kind == Kind::Text && !words.is_empty());
    given.or_else(words).unwrap_or_else(|| kind.name().to_owned()).into()
}

fn guessed(element: &Element, kind: Kind, page: Size, font_size: f64) -> Rect {
    let corner = Point::new(across(element, "x", page), down(element, "y", page));
    let (wide, tall) = (across(element, "width", page), down(element, "height", page));
    if kind == Kind::Text {
        let letters = element.text().trim().chars().count().max(1);
        let width = letters as f64 * font_size * 0.55;
        return Rect::new(corner.x, corner.y - font_size * 0.8, corner.x + width, corner.y + font_size * 0.2);
    }
    let or_some = |side: f64| if side > 0.0 { side } else { 20.0 };
    Rect::from_origin_size(corner, Size::new(or_some(wide), or_some(tall)))
}

struct Builder<'a> {
    document: &'a Document,
    page: Size,
    measured: &'a HashMap<Key, Rect>,
    outlines: &'a mut Outlines,
    items: Vec<Item>,
    trail: Vec<Arc<Element>>,
}

impl Builder<'_> {
    fn outline(&mut self, element: &Arc<Element>, kind: Kind) -> Option<Arc<BezPath>> {
        if kind == Kind::Group {
            return None;
        }
        if kind.needs_measuring() {
            let measured = self.measured.get(&element.key).copied();
            let bounds = measured.unwrap_or_else(|| {
                let size = resolved(&self.document.sheets, &self.trail, "font-size");
                let size = size.and_then(|size| length(&size, USUAL_FONT_SIZE)).unwrap_or(USUAL_FONT_SIZE);
                guessed(element, kind, self.page, size)
            });
            return Some(Arc::new(bounds.to_path(FLAT)));
        }
        if let Some((known, path)) = self.outlines.known.get(&element.key)
            && Arc::ptr_eq(known, element)
        {
            return path.clone();
        }
        let path = outline(element, self.page).map(|data| Arc::new(data.to_bez())).filter(|path| !path.is_empty());
        self.outlines.known.insert(element.key, (element.clone(), path.clone()));
        path
    }

    fn look(&self, element: &Element, above: Look) -> Look {
        let own = |name: &str| own(&self.document.sheets, element, name).filter(|value| value != "inherit");
        let stroke = own("stroke-width").and_then(|width| length(&width, self.page.width));
        Look {
            filled: own("fill").map_or(above.filled, |fill| fill != "none" && fill != "transparent"),
            stroked: own("stroke").map_or(above.stroked, |stroke| stroke != "none"),
            stroke: stroke.unwrap_or(above.stroke),
            visible: own("visibility").map_or(above.visible, |shown| shown == "visible"),
        }
    }

    fn add(
        &mut self,
        element: &Arc<Element>,
        parent: Option<usize>,
        depth: usize,
        above: Affine,
        look: Look,
        gone: bool,
    ) {
        let Some(kind) = Kind::of(element) else { return };
        self.trail.push(element.clone());
        let look = self.look(element, look);
        let gone = gone || own(&self.document.sheets, element, "display").is_some_and(|display| display == "none");
        let to_page = above * own_transform(element);
        let path = self.outline(element, kind);
        let place = self.items.len();
        self.items.push(Item {
            key: element.key,
            parent,
            depth,
            kind,
            to_page,
            bounds: path.as_ref().map(|path| (to_page * &**path).bounding_box()),
            path,
            hidden: gone || !look.visible && kind != Kind::Group,
            filled: look.filled && kind != Kind::Line || kind.needs_measuring() || kind == Kind::Image,
            stroke: if look.stroked { look.stroke } else { 0.0 },
            end: place + 1,
            name: name_of(element, kind),
        });
        if kind == Kind::Group {
            for child in element.elements() {
                self.add(child, Some(place), depth + 1, to_page, look, gone);
            }
            let inside = &self.items[place + 1..];
            let bounds = inside.iter().filter_map(|item| item.bounds).fold(None, grow);
            let end = self.items.len();
            (self.items[place].bounds, self.items[place].end) = (bounds, end);
        }
        self.trail.pop();
    }
}

fn crosses(line: Line, rect: &Rect) -> bool {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    let along = line.p1 - line.p0;
    for (start, step, low, high) in [(line.p0.x, along.x, rect.x0, rect.x1), (line.p0.y, along.y, rect.y0, rect.y1)] {
        if step.abs() < 1e-12 {
            if start < low || start > high {
                return false;
            }
            continue;
        }
        let (near, far) = ((low - start) / step, (high - start) / step);
        enter = enter.max(near.min(far));
        leave = leave.min(near.max(far));
    }
    enter <= leave
}

fn touches(path: &BezPath, filled: bool, rect: &Rect) -> bool {
    let mut lines = Vec::new();
    let (mut at, mut start) = (Point::ZERO, Point::ZERO);
    flatten(path, FLAT, |element| match element {
        PathEl::MoveTo(to) => (at, start) = (to, to),
        PathEl::LineTo(to) => {
            lines.push(Line::new(at, to));
            at = to;
        }
        _ => {
            lines.push(Line::new(at, start));
            at = start;
        }
    });
    lines.into_iter().any(|line| crosses(line, rect)) || filled && path.contains(rect.center())
}

impl Scene {
    pub fn build(document: &Document, measured: &HashMap<Key, Rect>, outlines: &mut Outlines) -> Scene {
        let root = document.root();
        let page = document.page().size();
        let mut builder = Builder { document, page, measured, outlines, items: Vec::new(), trail: vec![root.clone()] };
        let start = Look { filled: true, stroked: false, stroke: 1.0, visible: true };
        let look = builder.look(root, start);
        for child in root.elements() {
            builder.add(child, None, 0, Affine::IDENTITY, look, false);
        }
        let items = builder.items;
        let places: HashMap<Key, usize> = items.iter().enumerate().map(|(place, item)| (item.key, place)).collect();
        outlines.known.retain(|key, _| places.contains_key(key));
        Scene { items, places }
    }

    pub fn place(&self, key: Key) -> Option<usize> {
        self.places.get(&key).copied()
    }

    pub fn item(&self, key: Key) -> Option<&Item> {
        self.items.get(self.place(key)?)
    }

    pub fn within(&self, key: Key) -> &[Item] {
        self.place(key).map_or(&[], |place| &self.items[place..self.items[place].end])
    }

    pub fn parent(&self, key: Key) -> Option<Key> {
        self.item(key)?.parent.map(|parent| self.items[parent].key)
    }

    pub fn space_of(&self, key: Key) -> Affine {
        let parent = self.item(key).and_then(|item| item.parent);
        parent.map_or(Affine::IDENTITY, |parent| self.items[parent].to_page)
    }

    pub fn contains(&self, outer: Key, inner: Key) -> bool {
        match (self.place(outer), self.place(inner)) {
            (Some(outer), Some(inner)) => (outer..self.items[outer].end).contains(&inner),
            _ => false,
        }
    }

    pub fn shapes(&self) -> impl DoubleEndedIterator<Item = &Item> {
        self.items.iter().filter(|item| item.kind != Kind::Group)
    }

    pub fn hit(&self, point: Point, reach: f64) -> Option<Key> {
        let near = |item: &&Item| {
            let Some(path) = item.path.as_ref().filter(|_| !item.hidden) else { return false };
            let Some(back) = inverse(item.to_page) else { return false };
            let size = enlargement(item.to_page);
            let widest = item.stroke * size / 2.0 + reach;
            if item.bounds.is_none_or(|bounds| !bounds.inflate(widest, widest).contains(point)) {
                return false;
            }
            let local = back * point;
            let within = item.stroke / 2.0 + reach / size;
            item.filled && path.contains(local)
                || path.segments().any(|segment| segment.nearest(local, 1e-3).distance_sq <= within * within)
        };
        self.shapes().rev().find(near).map(|item| item.key)
    }

    pub fn touching(&self, area: Rect) -> Vec<Key> {
        let touched = |item: &&Item| {
            let Some(path) = item.path.as_ref().filter(|_| !item.hidden) else { return false };
            let Some(bounds) = item.bounds else { return false };
            area.contains_rect(bounds)
                || area.overlaps(bounds) && touches(&(item.to_page * &**path), item.filled, &area)
        };
        self.shapes().filter(touched).map(|item| item.key).collect()
    }

    pub fn outermost(&self, key: Key, scope: Option<Key>) -> Option<Key> {
        let mut current = key;
        loop {
            let parent = self.parent(current);
            if parent == scope {
                return Some(current);
            }
            current = parent?;
        }
    }

    pub fn bounds_of(&self, keys: &[Key]) -> Option<Rect> {
        keys.iter().filter_map(|key| self.item(*key)?.bounds).fold(None, grow)
    }

    pub fn painted_bounds(&self, keys: &[Key]) -> Option<Rect> {
        let shapes = keys.iter().flat_map(|key| self.within(*key));
        let painted = shapes.filter(|item| item.kind != Kind::Group).filter_map(|item| {
            let edge = item.stroke * enlargement(item.to_page) * 2.0 + 1.0;
            Some(item.bounds?.inflate(edge, edge))
        });
        painted.fold(None, grow)
    }

    pub fn frame(&self, keys: &[Key]) -> Option<Frame> {
        let [only] = keys else {
            return Some(Frame { bounds: self.bounds_of(keys)?, to_page: Affine::IDENTITY });
        };
        let to_page = self.item(*only)?.to_page;
        let back = inverse(to_page)?;
        let paths = self.within(*only).iter().filter_map(|item| Some((item.path.as_ref()?, item.to_page)));
        let bounds = paths.map(|(path, placed)| ((back * placed) * &**path).bounding_box()).fold(None, grow)?;
        Some(Frame { bounds, to_page })
    }
}
