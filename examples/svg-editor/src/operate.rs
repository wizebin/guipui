pub mod arrange;
pub mod details;
pub mod exchange;
pub mod masking;
pub mod outline;
pub mod painting;
pub mod shapes;

use std::sync::Arc;

use kurbo::Affine;

use crate::document::Place;
use crate::drawing::Drawing;
use crate::scene::Scene;
use crate::shape::Kind;
use crate::values::inverse;
use crate::xml::{Element, Key};

const FURTHEST: f64 = 1e7;

#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    Missing(Key),
    NoSuchParent(Key),
    NotAGroup(Key),
    BadPath,
    BadNumber(&'static str),
    BadId(String),
    BadDrawing(String),
    Unsuitable(&'static str),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Missing(key) => write!(formatter, "Nothing in the drawing has the id {}", key.0),
            Refusal::NoSuchParent(key) => write!(formatter, "There's no group with the id {}", key.0),
            Refusal::NotAGroup(key) => write!(formatter, "{} isn't a group", key.0),
            Refusal::BadPath => formatter.write_str("That path data can't be read"),
            Refusal::BadNumber(which) => write!(formatter, "The {which} isn't a number that can be used"),
            Refusal::BadId(id) => write!(formatter, "\"{id}\" can't be used as an id, or something else has it"),
            Refusal::BadDrawing(why) => write!(formatter, "That can't be read: {why}"),
            Refusal::Unsuitable(why) => formatter.write_str(why),
        }
    }
}

pub type Outcome<T> = Result<T, Refusal>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Order {
    #[default]
    Front,
    Back,
    InFrontOf(Key),
    Behind(Key),
    At(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub parent: Option<Key>,
    pub order: Order,
}

pub(super) fn sound(value: f64, which: &'static str) -> Outcome<f64> {
    if value.is_finite() && value.abs() <= FURTHEST { Ok(value) } else { Err(Refusal::BadNumber(which)) }
}

pub(super) fn positive(value: f64, which: &'static str) -> Outcome<f64> {
    if value > 0.0 { sound(value, which) } else { Err(Refusal::BadNumber(which)) }
}

pub fn targets(scene: &Scene, keys: &[Key]) -> Outcome<Vec<Key>> {
    let mut places = Vec::with_capacity(keys.len());
    for key in keys {
        places.push(scene.place(*key).ok_or(Refusal::Missing(*key))?);
    }
    places.sort_unstable();
    places.dedup();
    let mut kept: Vec<Key> = Vec::new();
    let mut end = 0;
    for place in places {
        if place >= end {
            kept.push(scene.items[place].key);
            end = scene.items[place].end;
        }
    }
    if kept.is_empty() { Err(Refusal::Unsuitable("There's nothing to do it to")) } else { Ok(kept) }
}

pub(super) fn resolve(drawing: &mut Drawing, spot: Spot) -> Outcome<(Key, Affine, Place)> {
    let scene = drawing.scene();
    let root = drawing.document().root().key;
    let (parent, space) = match spot.parent.filter(|parent| *parent != root) {
        None => (root, Affine::IDENTITY),
        Some(parent) => {
            let item = scene.item(parent).ok_or(Refusal::NoSuchParent(parent))?;
            if item.kind != Kind::Group {
                return Err(Refusal::NotAGroup(parent));
            }
            (parent, item.to_page)
        }
    };
    let holder = drawing.document().find(parent).ok_or(Refusal::NoSuchParent(parent))?;
    let siblings: Vec<Key> =
        holder.elements().filter(|child| Kind::of(child).is_some()).map(|child| child.key).collect();
    let beside = |key: Key| if siblings.contains(&key) { Ok(key) } else { Err(Refusal::Missing(key)) };
    let at = |index: usize| siblings.get(index).map_or(Place::Last, |key| Place::Before(*key));
    let place = match spot.order {
        Order::Front => siblings.last().map_or(Place::Last, |key| Place::After(*key)),
        Order::Back => at(0),
        Order::InFrontOf(key) => Place::After(beside(key)?),
        Order::Behind(key) => Place::Before(beside(key)?),
        Order::At(index) => at(index),
    };
    if inverse(space).is_none() {
        return Err(Refusal::Unsuitable("That group is squashed flat, so nothing can be put in it"));
    }
    Ok((parent, space, place))
}

pub(super) fn put(drawing: &mut Drawing, parent: Key, place: Place, element: Arc<Element>) -> Outcome<()> {
    let placed = drawing.change(|document| document.put(parent, place, element));
    if placed { Ok(()) } else { Err(Refusal::NoSuchParent(parent)) }
}

pub(super) fn find(drawing: &Drawing, key: Key) -> Outcome<Arc<Element>> {
    drawing.document().find(key).ok_or(Refusal::Missing(key))
}
