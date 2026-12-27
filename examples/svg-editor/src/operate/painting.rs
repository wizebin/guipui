use std::collections::HashSet;

use super::{Outcome, Refusal, find, sound, targets};
use crate::drawing::Drawing;
use crate::gradient::{Gradient, read, write};
use crate::shape::Kind;
use crate::style::{clear, link, linked, own, resolved, set};
use crate::values::{Ink, length, number};
use crate::xml::{Element, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Fill,
    Stroke,
}

impl Channel {
    pub fn property(self) -> &'static str {
        match self {
            Channel::Fill => "fill",
            Channel::Stroke => "stroke",
        }
    }

    fn opacity(self) -> &'static str {
        match self {
            Channel::Fill => "fill-opacity",
            Channel::Stroke => "stroke-opacity",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Coat {
    Bare,
    Solid(Ink),
    Gradient(Gradient),
    Other(String),
}

pub fn coat_of(drawing: &Drawing, key: Key, channel: Channel) -> Outcome<Coat> {
    let document = drawing.document();
    let trail = document.trail(key);
    if trail.is_empty() {
        return Err(Refusal::Missing(key));
    }
    let look = |name: &str| resolved(&document.sheets, &trail, name);
    let usual = if channel == Channel::Fill { "#000000" } else { "none" };
    let value = look(channel.property()).unwrap_or_else(|| usual.to_owned());
    if value == "none" {
        return Ok(Coat::Bare);
    }
    if let Some(gradient) = linked(&value).and_then(|id| read(document, id)) {
        return Ok(Coat::Gradient(gradient));
    }
    let opacity = look(channel.opacity()).and_then(|opacity| length(&opacity, 1.0)).unwrap_or(1.0).clamp(0.0, 1.0);
    Ok(match Ink::parse(&value) {
        Some(ink) => Coat::Solid(Ink { alpha: ink.alpha * opacity, ..ink }),
        None => Coat::Other(value),
    })
}

fn shapes(drawing: &mut Drawing, keys: &[Key]) -> Outcome<Vec<Key>> {
    let scene = drawing.scene();
    let inside = targets(&scene, keys)?;
    let inside = inside.iter().flat_map(|key| scene.within(*key)).filter(|item| item.kind != Kind::Group);
    Ok(inside.map(|item| item.key).collect())
}

fn link_of(drawing: &Drawing, key: Key, channel: Channel) -> Option<String> {
    let trail = drawing.document().trail(key);
    linked(&resolved(&drawing.document().sheets, &trail, channel.property())?).map(str::to_owned)
}

pub fn coat(drawing: &mut Drawing, keys: &[Key], channel: Channel, coat: &Coat) -> Outcome<()> {
    if let Coat::Gradient(gradient) = coat {
        if gradient.stops.is_empty() {
            return Err(Refusal::Unsuitable("A gradient needs at least one colour"));
        }
        if gradient.stops.iter().any(|stop| !(0.0..=1.0).contains(&stop.offset)) {
            return Err(Refusal::BadNumber("position of a colour"));
        }
    }
    for key in shapes(drawing, keys)? {
        coat_one(drawing, key, channel, coat)?;
    }
    Ok(())
}

fn coat_one(drawing: &mut Drawing, key: Key, channel: Channel, coat: &Coat) -> Outcome<()> {
    let old = link_of(drawing, key, channel);
    let sheets = drawing.document().sheets.clone();
    let (value, alpha) = match coat {
        Coat::Bare => ("none".to_owned(), None),
        Coat::Solid(ink) => (ink.hex(), Some(ink.alpha).filter(|alpha| *alpha < 1.0)),
        Coat::Other(value) => (value.clone(), None),
        Coat::Gradient(gradient) => {
            // A gradient something else uses as well is left as it is, and this gets one of its own.
            let says = own(&sheets, &*find(drawing, key)?, channel.property());
            let only = says.as_deref().and_then(linked).filter(|id| drawing.document().uses_of(id) == 1);
            let only = only.and_then(|id| drawing.document().by_id(id)).filter(|it| it.tag().ends_with("Gradient"));
            if let Some(own) = only {
                drawing.change(|document| {
                    let before = document.clone();
                    document.edit(own.key, |element| write(&before, element, gradient));
                });
                return Ok(());
            }
            let id = drawing.document().fresh_id("gradient");
            let mut element = Element::new("linearGradient").with("id", &id);
            write(drawing.document(), &mut element, gradient);
            drawing.change(|document| document.define(element));
            (link(&id), None)
        }
    };
    find(drawing, key)?;
    drawing.change(|document| {
        document.edit(key, |element| {
            set(&sheets, element, channel.property(), Some(&value));
            set(&sheets, element, channel.opacity(), alpha.map(number).as_deref());
        });
        if let Some(old) = old.filter(|old| linked(&value) != Some(old)) {
            document.forget(&old);
        }
    });
    if alpha.is_none() && !matches!(coat, Coat::Bare) {
        let trail = drawing.document().trail(key);
        let inherited =
            resolved(&sheets, &trail, channel.opacity()).is_some_and(|opacity| length(&opacity, 1.0) != Some(1.0));
        if inherited {
            drawing
                .change(|document| document.edit(key, |element| set(&sheets, element, channel.opacity(), Some("1"))));
        }
    }
    Ok(())
}

fn set_on_shapes(drawing: &mut Drawing, keys: &[Key], name: &str, value: Option<&str>) -> Outcome<()> {
    let keys: HashSet<Key> = shapes(drawing, keys)?.into_iter().collect();
    drawing.change(|document| {
        let sheets = document.sheets.clone();
        document.edit_all(&keys, |element| set(&sheets, element, name, value));
    });
    Ok(())
}

pub fn set_stroke_width(drawing: &mut Drawing, keys: &[Key], width: f64) -> Outcome<()> {
    if width < 0.0 {
        return Err(Refusal::BadNumber("outline width"));
    }
    let width = number(sound(width, "outline width")?);
    set_on_shapes(drawing, keys, "stroke-width", Some(&width))
}

pub fn set_dashes(drawing: &mut Drawing, keys: &[Key], dashes: &[f64]) -> Outcome<()> {
    if dashes.iter().any(|dash| !dash.is_finite() || *dash < 0.0) {
        return Err(Refusal::BadNumber("dash"));
    }
    let written = dashes.iter().map(|dash| number(*dash)).collect::<Vec<_>>().join(" ");
    set_on_shapes(drawing, keys, "stroke-dasharray", Some(if dashes.is_empty() { "none" } else { &written }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

impl Cap {
    pub const ALL: [Cap; 3] = [Cap::Butt, Cap::Round, Cap::Square];

    pub fn word(self) -> &'static str {
        match self {
            Cap::Butt => "butt",
            Cap::Round => "round",
            Cap::Square => "square",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

impl Join {
    pub const ALL: [Join; 3] = [Join::Miter, Join::Round, Join::Bevel];

    pub fn word(self) -> &'static str {
        match self {
            Join::Miter => "miter",
            Join::Round => "round",
            Join::Bevel => "bevel",
        }
    }
}

pub fn set_cap(drawing: &mut Drawing, keys: &[Key], cap: Cap) -> Outcome<()> {
    set_on_shapes(drawing, keys, "stroke-linecap", Some(cap.word()))
}

pub fn set_join(drawing: &mut Drawing, keys: &[Key], join: Join) -> Outcome<()> {
    set_on_shapes(drawing, keys, "stroke-linejoin", Some(join.word()))
}

pub fn set_opacity(drawing: &mut Drawing, keys: &[Key], opacity: f64) -> Outcome<()> {
    if !(0.0..=1.0).contains(&opacity) {
        return Err(Refusal::BadNumber("opacity"));
    }
    let keys: HashSet<Key> = targets(&drawing.scene(), keys)?.into_iter().collect();
    let written = number(opacity);
    drawing.change(|document| {
        let sheets = document.sheets.clone();
        document.edit_all(&keys, |element| match opacity < 1.0 {
            true => set(&sheets, element, "opacity", Some(&written)),
            false => clear(&sheets, element, "opacity", "1"),
        });
    });
    Ok(())
}
