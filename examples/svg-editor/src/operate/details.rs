use std::sync::Arc;

use super::{Outcome, Refusal, find, targets};
use crate::document::{Document, repoint};
use crate::drawing::Drawing;
use crate::style::{clear, set};
use crate::xml::{Element, Key, Node};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub name: Option<String>,
    pub description: Option<String>,
}

fn write_note(element: &mut Element, tag: &str, words: Option<&str>) {
    let words = words.map(str::trim).filter(|words| !words.is_empty());
    let found = element.children.iter().position(|child| child.element().is_some_and(|child| child.tag() == tag));
    let prefix = if element.name.starts_with("svg:") { "svg:" } else { "" };
    match (found, words) {
        (Some(at), Some(words)) => {
            if let Node::Element(note) = &mut element.children[at] {
                Arc::make_mut(note).set_text(words);
            }
        }
        (Some(at), None) => {
            element.children.remove(at);
        }
        (None, Some(words)) => {
            let mut note = Element::new(&format!("{prefix}{tag}"));
            note.set_text(words);
            let title = element.children.iter().position(|child| child.element().is_some_and(|it| it.tag() == "title"));
            let at = if tag == "title" { 0 } else { title.map_or(0, |title| title + 1) };
            element.children.insert(at, Node::Element(Arc::new(note)));
        }
        (None, None) => {}
    }
}

pub(super) fn write_details(element: &mut Element, details: &Details) {
    if details.name.is_some() {
        write_note(element, "title", details.name.as_deref());
    }
    if details.description.is_some() {
        write_note(element, "desc", details.description.as_deref());
    }
}

pub fn note(element: &Element, tag: &str) -> Option<String> {
    let note = element.elements().find(|child| child.tag() == tag)?;
    Some(note.text().trim().to_owned()).filter(|words| !words.is_empty())
}

pub fn rename(drawing: &mut Drawing, key: Key, name: &str) -> Outcome<()> {
    find(drawing, key)?;
    drawing.change(|document| document.edit(key, |element| write_note(element, "title", Some(name))));
    Ok(())
}

pub fn describe(drawing: &mut Drawing, key: Key, description: &str) -> Outcome<()> {
    find(drawing, key)?;
    drawing.change(|document| document.edit(key, |element| write_note(element, "desc", Some(description))));
    Ok(())
}

pub fn set_id(drawing: &mut Drawing, key: Key, id: &str) -> Outcome<()> {
    let element = find(drawing, key)?;
    let id = id.trim();
    if element.id().unwrap_or_default() == id {
        return Ok(());
    }
    let allowed = |letter: char| letter.is_alphanumeric() || matches!(letter, '-' | '_' | '.');
    let starts = id.chars().next().is_none_or(|first| first.is_alphabetic() || first == '_');
    if !starts || !id.chars().all(allowed) || !id.is_empty() && drawing.document().by_id(id).is_some() {
        return Err(Refusal::BadId(id.to_owned()));
    }
    let old = element.id().map(str::to_owned);
    if id.is_empty() && old.as_deref().is_some_and(|old| drawing.document().uses_of(old) > 0) {
        return Err(Refusal::Unsuitable("Something else in the drawing uses that id"));
    }
    drawing.change(|document: &mut Document| {
        document.edit(key, |element| if id.is_empty() { element.unset("id") } else { element.set("id", id) });
        if let Some(old) = old.filter(|_| !id.is_empty()) {
            repoint(Arc::make_mut(&mut document.tree.root), &old, id);
        }
    });
    Ok(())
}

pub fn set_hidden(drawing: &mut Drawing, keys: &[Key], hidden: bool) -> Outcome<()> {
    let keys = targets(&drawing.scene(), keys)?;
    drawing.change(|document| {
        let sheets = document.sheets.clone();
        for key in keys {
            document.edit(key, |element| match hidden {
                true => set(&sheets, element, "display", Some("none")),
                false => clear(&sheets, element, "display", "inline"),
            });
        }
    });
    Ok(())
}
