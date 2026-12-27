use std::sync::Arc;

use kurbo::{Affine, Point, Rect, Vec2};

use super::details::{Details, write_details};
use super::{Order, Outcome, Refusal, Spot, find, positive, put, resolve, sound, targets};
use crate::document::{Document, Place, url_ids};
use crate::drawing::Drawing;
use crate::scene::Scene;
use crate::shape::{Kind, apply, own_transform, place_in, set_transform};
use crate::style::{INHERITED, linked, own, set};
use crate::values::{inverse, number};
use crate::xml::{Element, Key, Node};

fn is_tethered(document: &Document, element: &Element) -> bool {
    let says = |name: &str| own(&document.sheets, element, name).filter(|value| value != "none");
    if ["clip-path", "mask", "filter"].iter().any(|name| says(name).is_some()) {
        return true;
    }
    ["fill", "stroke"].iter().any(|name| {
        let Some(paint) = says(name).as_deref().and_then(linked).and_then(|id| document.by_id(id)) else {
            return false;
        };
        let mut next = Some(paint);
        for _ in 0..16 {
            let Some(paint) = next else { return false };
            if paint.tag() == "pattern" {
                return true;
            }
            if let Some(units) = paint.get("gradientUnits") {
                return units == "userSpaceOnUse";
            }
            next = paint.href().and_then(|href| href.strip_prefix('#')).and_then(|id| document.by_id(id));
        }
        false
    })
}

pub fn transform(drawing: &mut Drawing, keys: &[Key], by: Affine, whole: bool) -> Outcome<()> {
    let scene = drawing.scene();
    if !by.as_coeffs().iter().all(|part| part.is_finite()) || inverse(by).is_none() {
        return Err(Refusal::BadNumber("size"));
    }
    let mut steps: Vec<(Key, Affine)> = Vec::new();
    for key in targets(&scene, keys)? {
        let to_page = scene.item(key).ok_or(Refusal::Missing(key))?.to_page;
        // Something already squashed flat has no space of its own left to work in.
        if let Some(back) = inverse(to_page) {
            steps.push((key, back * by * to_page));
        }
    }
    let page = drawing.page();
    drawing.change(|document| {
        for (key, local) in steps {
            let freely = !whole && document.find(key).is_some_and(|element| !is_tethered(document, &element));
            document.edit(key, |element| apply(element, local, freely, page));
        }
    });
    Ok(())
}

pub fn move_by(drawing: &mut Drawing, keys: &[Key], by: Vec2) -> Outcome<()> {
    sound(by.x, "distance")?;
    sound(by.y, "distance")?;
    transform(drawing, keys, Affine::translate(by), false)
}

pub fn rotate(drawing: &mut Drawing, keys: &[Key], degrees: f64, about: Option<Point>) -> Outcome<()> {
    let middle = bounds(&drawing.scene(), keys)?.center();
    let turn = Affine::rotate_about(sound(degrees, "angle")?.to_radians(), about.unwrap_or(middle));
    transform(drawing, keys, turn, true)
}

pub fn bounds(scene: &Scene, keys: &[Key]) -> Outcome<Rect> {
    let keys = targets(scene, keys)?;
    scene.bounds_of(&keys).ok_or(Refusal::Unsuitable("That has no size"))
}

pub fn fit(drawing: &mut Drawing, keys: &[Key], to: Rect) -> Outcome<()> {
    let from = bounds(&drawing.scene(), keys)?;
    let ratio = |to: f64, from: f64, which: &'static str| match from < 1e-9 {
        true => Ok(1.0),
        false => Ok(positive(to, which)? / from),
    };
    let (across, down) = (ratio(to.width(), from.width(), "width")?, ratio(to.height(), from.height(), "height")?);
    sound(to.x0, "position")?;
    sound(to.y0, "position")?;
    let by = Affine::translate(to.origin().to_vec2())
        * Affine::scale_non_uniform(across, down)
        * Affine::translate(-from.origin().to_vec2());
    transform(drawing, keys, by, false)
}

pub fn flip(drawing: &mut Drawing, keys: &[Key], across: bool) -> Outcome<()> {
    let middle = bounds(&drawing.scene(), keys)?.center().to_vec2();
    let mirror = if across { Affine::FLIP_X } else { Affine::FLIP_Y };
    transform(drawing, keys, Affine::translate(middle) * mirror * Affine::translate(-middle), false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

pub fn align(drawing: &mut Drawing, keys: &[Key], side: Side) -> Outcome<()> {
    let scene = drawing.scene();
    let keys = targets(&scene, keys)?;
    let around = if keys.len() == 1 { drawing.document().page() } else { bounds(&scene, &keys)? };
    for key in keys {
        let Some(own) = scene.bounds_of(&[key]) else { continue };
        let by = match side {
            Side::Left => Vec2::new(around.x0 - own.x0, 0.0),
            Side::Center => Vec2::new(around.center().x - own.center().x, 0.0),
            Side::Right => Vec2::new(around.x1 - own.x1, 0.0),
            Side::Top => Vec2::new(0.0, around.y0 - own.y0),
            Side::Middle => Vec2::new(0.0, around.center().y - own.center().y),
            Side::Bottom => Vec2::new(0.0, around.y1 - own.y1),
        };
        move_by(drawing, &[key], by)?;
    }
    Ok(())
}

pub fn move_to(drawing: &mut Drawing, keys: &[Key], spot: Spot) -> Outcome<()> {
    let scene = drawing.scene();
    let keys = targets(&scene, keys)?;
    if let Some(parent) = spot.parent
        && keys.iter().any(|key| scene.contains(*key, parent))
    {
        return Err(Refusal::Unsuitable("A group can't go inside itself"));
    }
    let beside = match spot.order {
        Order::InFrontOf(key) | Order::Behind(key) => Some(key),
        _ => None,
    };
    if beside.is_some_and(|beside| keys.contains(&beside)) {
        return Ok(());
    }
    resolve(drawing, spot)?;
    let mut taken = Vec::new();
    for key in &keys {
        let to_page = scene.item(*key).ok_or(Refusal::Missing(*key))?.to_page;
        let element = drawing.change(|document| document.take(*key)).ok_or(Refusal::Missing(*key))?;
        taken.push((element, to_page, scene.parent(*key)));
    }
    let (parent, space, mut place) = resolve(drawing, spot)?;
    let back = inverse(space).ok_or(Refusal::NoSuchParent(parent))?;
    for (mut element, to_page, old_parent) in taken {
        if old_parent != spot.parent {
            set_transform(Arc::make_mut(&mut element), back * to_page);
        }
        let key = element.key;
        put(drawing, parent, place, element)?;
        place = Place::After(key);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    ToFront,
    Forward,
    Backward,
    ToBack,
}

pub fn reorder(drawing: &mut Drawing, keys: &[Key], step: Step) -> Outcome<()> {
    let scene = drawing.scene();
    let mut keys = targets(&scene, keys)?;
    if matches!(step, Step::ToBack | Step::Forward) {
        keys.reverse();
    }
    let chosen = keys.clone();
    for key in keys {
        let parent = scene.parent(key);
        let holder = match parent {
            Some(parent) => find(drawing, parent)?,
            None => drawing.document().root().clone(),
        };
        let siblings: Vec<Key> =
            holder.elements().filter(|child| Kind::of(child).is_some()).map(|child| child.key).collect();
        let Some(at) = siblings.iter().position(|sibling| *sibling == key) else { continue };
        let next = match step {
            Step::Forward => siblings.get(at + 1),
            Step::Backward => at.checked_sub(1).and_then(|before| siblings.get(before)),
            _ => None,
        };
        let order = match (step, next.filter(|next| !chosen.contains(next))) {
            (Step::ToFront, _) => Order::Front,
            (Step::ToBack, _) => Order::Back,
            (Step::Forward, Some(next)) => Order::InFrontOf(*next),
            (Step::Backward, Some(next)) => Order::Behind(*next),
            _ => continue,
        };
        move_to(drawing, &[key], Spot { parent, order })?;
    }
    Ok(())
}

pub fn group(drawing: &mut Drawing, keys: &[Key], details: &Details) -> Outcome<Key> {
    let scene = drawing.scene();
    let keys = targets(&scene, keys)?;
    let front = *keys.last().ok_or(Refusal::Unsuitable("There's nothing to group"))?;
    let spot = Spot { parent: scene.parent(front), order: Order::InFrontOf(front) };
    let (parent, _, place) = resolve(drawing, spot)?;
    let mut holder = Element::new("g");
    write_details(&mut holder, details);
    let made = holder.key;
    put(drawing, parent, place, Arc::new(holder))?;
    move_to(drawing, &keys, Spot { parent: Some(made), order: Order::Front })?;
    Ok(made)
}

pub fn ungroup(drawing: &mut Drawing, key: Key) -> Outcome<Vec<Key>> {
    let holder = find(drawing, key)?;
    if Kind::of(&holder) != Some(Kind::Group) || holder.key == drawing.document().root().key {
        return Err(Refusal::NotAGroup(key));
    }
    let sheets = drawing.document().sheets.clone();
    let says = |name: &str| own(&sheets, &holder, name).filter(|value| value != "none");
    if ["mask", "clip-path"].iter().any(|name| says(name).is_some()) {
        return Err(Refusal::Unsuitable("Release its mask before ungrouping it"));
    }
    if says("filter").is_some() || holder.tag() != "g" {
        return Err(Refusal::Unsuitable("That group does something of its own, so it can't be taken apart"));
    }
    let id = holder.id().filter(|id| drawing.document().uses_of(id) > 0);
    if id.is_some() {
        return Err(Refusal::Unsuitable("Something else in the drawing uses that group"));
    }
    let parent = drawing.document().parent(key).ok_or(Refusal::Missing(key))?.key;
    let shift = own_transform(&holder);
    let handed: Vec<(&str, String)> =
        INHERITED.iter().filter_map(|name| Some((*name, own(&sheets, &holder, name)?))).collect();
    let opacity: f64 = says("opacity").and_then(|opacity| opacity.parse().ok()).unwrap_or(1.0);
    let hidden = own(&sheets, &holder, "display").is_some_and(|display| display == "none");
    let mut let_out = Vec::new();
    let mut after = key;
    for child in holder.children.iter().filter_map(Node::element) {
        if matches!(child.tag(), "title" | "desc") {
            continue;
        }
        let mut child = (**child).clone();
        if Kind::of(&child).is_some() {
            place_in(&mut child, shift);
            for (name, value) in &handed {
                if own(&sheets, &child, name).is_none_or(|value| value == "inherit") {
                    set(&sheets, &mut child, name, Some(value));
                }
            }
            if opacity < 1.0 {
                let old = own(&sheets, &child, "opacity").and_then(|old| old.parse().ok()).unwrap_or(1.0);
                set(&sheets, &mut child, "opacity", Some(&number(old * opacity)));
            }
            if hidden {
                set(&sheets, &mut child, "display", Some("none"));
            }
            let_out.push(child.key);
        }
        let own_key = child.key;
        // The key is in the tree twice until the group goes, and the first is the one still inside it.
        drawing.change(|document| {
            document.edit(key, |holder| {
                holder.children.retain(|node| node.element().is_none_or(|element| element.key != own_key))
            })
        });
        put(drawing, parent, Place::After(after), Arc::new(child))?;
        after = own_key;
    }
    drawing.change(|document| document.take(key));
    Ok(let_out)
}

pub fn delete(drawing: &mut Drawing, keys: &[Key]) -> Outcome<()> {
    let keys = targets(&drawing.scene(), keys)?;
    for key in keys {
        let element = find(drawing, key)?;
        let mut links = Vec::new();
        element.for_each(&mut |inner| {
            for attribute in &inner.attributes {
                links.extend(url_ids(&attribute.value));
            }
        });
        drawing.change(|document| {
            document.take(key);
            links.iter().for_each(|id| document.forget(id));
        });
    }
    Ok(())
}

pub fn duplicate(drawing: &mut Drawing, keys: &[Key], by: Vec2) -> Outcome<Vec<Key>> {
    let scene = drawing.scene();
    let keys = targets(&scene, keys)?;
    let mut front: Vec<(Option<Key>, Key)> = Vec::new();
    for key in &keys {
        let parent = scene.parent(*key);
        front.retain(|(other, _)| *other != parent);
        front.push((parent, *key));
    }
    let mut copies = Vec::new();
    for key in &keys {
        let mut copy = find(drawing, *key)?.renewed();
        // Two things can't share an id, and nothing points at the copy.
        copy.change_each(&mut |element| element.unset("id"));
        let parent = scene.parent(*key);
        let Some((_, after)) = front.iter_mut().find(|(other, _)| *other == parent) else { continue };
        let holder = parent.unwrap_or(drawing.document().root().key);
        let made = copy.key;
        put(drawing, holder, Place::After(*after), Arc::new(copy))?;
        *after = made;
        copies.push(made);
    }
    if by != Vec2::ZERO {
        move_by(drawing, &copies, by)?;
    }
    Ok(copies)
}

pub fn set_page(drawing: &mut Drawing, width: f64, height: f64) -> Outcome<()> {
    let (width, height) = (number(positive(width, "page width")?), number(positive(height, "page height")?));
    let corner = drawing.document().page().origin();
    let view = format!("{} {} {width} {height}", number(corner.x), number(corner.y));
    drawing.change(|document| {
        let root = document.root().key;
        document.edit(root, |root| {
            root.set("viewBox", &view);
            root.set("width", &width);
            root.set("height", &height);
        })
    });
    Ok(())
}
