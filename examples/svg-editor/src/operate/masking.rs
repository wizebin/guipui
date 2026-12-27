use std::sync::Arc;

use kurbo::{Affine, Rect};

use super::arrange::{group, ungroup};
use super::details::Details;
use super::{Outcome, Refusal, find, put, targets};
use crate::document::Place;
use crate::drawing::Drawing;
use crate::shape::{Kind, own_transform, place_in, set_transform};
use crate::style::{link, linked, own, set};
use crate::values::{inverse, number};
use crate::xml::{Element, Key, Node};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Through {
    Light,
    Outline,
}

impl Through {
    fn property(self) -> &'static str {
        match self {
            Through::Light => "mask",
            Through::Outline => "clip-path",
        }
    }
}

pub fn mask(drawing: &mut Drawing, keys: &[Key], shape: Key, through: Through) -> Outcome<Key> {
    let scene = drawing.scene();
    let keys = targets(&scene, keys)?;
    let item = scene.item(shape).ok_or(Refusal::Missing(shape))?;
    if keys.iter().any(|key| scene.contains(*key, shape) || scene.contains(shape, *key)) {
        return Err(Refusal::Unsuitable("The mask has to be something other than what it covers"));
    }
    let pieces: Vec<Key> = match through {
        Through::Light => vec![shape],
        // Groups aren't allowed in a clip path, so what's in them goes in by itself.
        Through::Outline => {
            scene.within(shape).iter().filter(|item| item.kind != Kind::Group).map(|item| item.key).collect()
        }
    };
    let edge = scene.painted_bounds(&[shape]).or(item.bounds).unwrap_or(Rect::ZERO);
    let holder = group(drawing, &keys, &Details::default())?;
    let to_group = inverse(drawing.scene().item(holder).map_or(Affine::IDENTITY, |item| item.to_page))
        .ok_or(Refusal::Unsuitable("That group is squashed flat"))?;
    let mut contents = Vec::new();
    for piece in pieces {
        let to_page = scene.item(piece).map_or(Affine::IDENTITY, |item| item.to_page);
        let mut element = (*find(drawing, piece)?).clone();
        set_transform(&mut element, to_group * to_page);
        contents.push(Node::Element(Arc::new(element)));
    }
    drawing.change(|document| document.take(shape));
    let id = drawing.document().fresh_id(if through == Through::Light { "mask" } else { "clip" });
    let mut frame = Element::new(if through == Through::Light { "mask" } else { "clipPath" }).with("id", &id);
    if through == Through::Light {
        let area = to_group.transform_rect_bbox(edge);
        frame.set("maskUnits", "userSpaceOnUse");
        let sides = [("x", area.x0), ("y", area.y0), ("width", area.width()), ("height", area.height())];
        sides.iter().for_each(|(name, value)| frame.set(name, &number(*value)));
    }
    frame.children = contents;
    drawing.change(|document| {
        document.define(frame);
        let sheets = document.sheets.clone();
        document.edit(holder, |element| set(&sheets, element, through.property(), Some(&link(&id))));
    });
    Ok(holder)
}

pub fn is_masked(drawing: &Drawing, element: &Element) -> bool {
    let sheets = &drawing.document().sheets;
    ["mask", "clip-path"].iter().any(|name| own(sheets, element, name).as_deref().and_then(linked).is_some())
}

pub fn release(drawing: &mut Drawing, key: Key) -> Outcome<Vec<Key>> {
    let target = find(drawing, key)?;
    let sheets = drawing.document().sheets.clone();
    let parent = drawing.document().parent(key).ok_or(Refusal::Missing(key))?.key;
    let mut freed = Vec::new();
    let mut after = key;
    for name in ["mask", "clip-path"] {
        let Some(id) = own(&sheets, &target, name).as_deref().and_then(linked).map(str::to_owned) else { continue };
        let frame = drawing.document().by_id(&id);
        let relative = frame.as_ref().is_some_and(|frame| {
            [frame.get("maskContentUnits"), frame.get("clipPathUnits")].contains(&Some("objectBoundingBox"))
        });
        if relative {
            return Err(Refusal::Unsuitable("That mask is sized by what it covers, so it can't be taken off"));
        }
        let shift = own_transform(&target) * frame.as_ref().map_or(Affine::IDENTITY, |frame| own_transform(frame));
        for piece in frame.iter().flat_map(|frame| frame.elements()).filter(|piece| Kind::of(piece).is_some()) {
            let mut piece = piece.renewed();
            if drawing.document().uses_of(&id) > 1 {
                piece.change_each(&mut |element| element.unset("id"));
            }
            place_in(&mut piece, shift);
            let made = piece.key;
            put(drawing, parent, Place::After(after), Arc::new(piece))?;
            after = made;
            freed.push(made);
        }
        drawing.change(|document| {
            document.edit(key, |element| set(&sheets, element, name, None));
            document.forget(&id);
        });
    }
    if freed.is_empty() && !is_masked(drawing, &target) {
        return Err(Refusal::Unsuitable("That has no mask"));
    }
    // A group with nothing left to say was only there to be masked.
    let bare = find(drawing, key)?;
    let mut let_go = if bare.tag() == "g" && bare.attributes.is_empty() { ungroup(drawing, key)? } else { vec![key] };
    let_go.extend(freed);
    Ok(let_go)
}
