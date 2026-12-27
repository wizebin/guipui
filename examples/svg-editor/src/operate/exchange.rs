use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use kurbo::{Affine, Point, Rect, Vec2};

use super::arrange::transform;
use super::{Outcome, Refusal, Spot, put, resolve, targets};
use crate::document::{Document, NAMESPACE, Place, mentioned_ids, repoint};
use crate::drawing::Drawing;
use crate::shape::{Kind, own_transform, place_in, set_transform};
use crate::style::{INHERITED, Sheets, own, resolved, set};
use crate::values::{inverse, length, number};
use crate::xml::{Element, Key, Node, escape_text};

const NEW_LINE: &str = "\n  ";

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '-' | '_') || !letter.is_ascii()
}

fn replace_name(css: &str, mark: &str, with: &str) -> String {
    let mut changed = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find(mark) {
        let end = at + mark.len();
        changed.push_str(&rest[..at]);
        let whole = !rest[end..].starts_with(is_word);
        changed.push_str(if whole { with } else { mark });
        rest = &rest[end..];
    }
    changed.push_str(rest);
    changed
}

fn classes_in(css: &str) -> BTreeSet<String> {
    let names = css.split('.').skip(1).map(|after| after.split(|letter| !is_word(letter)).next().unwrap_or_default());
    names.filter(|name| name.starts_with(|first: char| !first.is_ascii_digit())).map(str::to_owned).collect()
}

fn sheet_texts(root: &Element) -> Vec<Arc<Element>> {
    let mut sheets = Vec::new();
    fn search(element: &Element, sheets: &mut Vec<Arc<Element>>) {
        for child in element.elements() {
            if child.tag() == "style" {
                sheets.push(child.clone());
            }
            search(child, sheets);
        }
    }
    search(root, &mut sheets);
    sheets
}

fn spaces(root: &Element) -> impl Iterator<Item = (&str, &str)> {
    root.attributes.iter().filter(|it| it.name.starts_with("xmlns:")).map(|it| (&*it.name, &*it.value))
}

pub fn export(drawing: &mut Drawing, keys: &[Key]) -> Outcome<String> {
    let scene = drawing.scene();
    let keys = targets(&scene, keys)?;
    let document = drawing.document();
    let mut pieces: Vec<Element> = Vec::new();
    for key in &keys {
        let trail = document.trail(*key);
        let (Some(element), above) = (trail.last(), &trail[..trail.len().saturating_sub(1)]) else {
            return Err(Refusal::Missing(*key));
        };
        let mut piece = (**element).clone();
        set_transform(&mut piece, scene.space_of(*key) * own_transform(element));
        for name in INHERITED {
            if own(&document.sheets, element, name).is_none()
                && let Some(value) = resolved(&document.sheets, above, name)
            {
                set(&document.sheets, &mut piece, name, Some(&value));
            }
        }
        pieces.push(piece);
    }
    let mut wanted: Vec<String> = pieces.iter().flat_map(mentioned_ids).collect();
    let mut known: HashSet<String> = HashSet::new();
    pieces.iter().for_each(|piece| piece.for_each(&mut |it| known.extend(it.id().map(str::to_owned))));
    let mut needed: Vec<Element> = Vec::new();
    while let Some(id) = wanted.pop() {
        if known.insert(id.clone())
            && let Some(element) = document.by_id(&id)
        {
            wanted.extend(mentioned_ids(&element));
            needed.push((*element).clone());
        }
    }
    let area = scene.painted_bounds(&keys).unwrap_or_else(|| document.page());
    let (width, height) = (number(area.width()), number(area.height()));
    let mut root = Element::new("svg").with("xmlns", NAMESPACE);
    spaces(document.root()).for_each(|(name, value)| root.set(name, value));
    root.set("width", &width);
    root.set("height", &height);
    root.set("viewBox", &format!("{} {} {width} {height}", number(area.x0), number(area.y0)));
    let styled = pieces.iter().chain(&needed).any(|piece| {
        let mut classed = false;
        piece.for_each(&mut |it| classed |= it.get("class").is_some());
        classed
    });
    let sheets = sheet_texts(document.root()).into_iter().filter(|_| styled).map(|sheet| (*sheet).clone());
    let sheets: Vec<Element> = sheets.collect();
    let mut contents = Vec::new();
    if !needed.is_empty() {
        contents.push(Element::new("defs").holding(needed));
    }
    for element in sheets.into_iter().chain(contents).chain(pieces) {
        root.children.push(Node::Raw(NEW_LINE.into()));
        root.children.push(Node::Element(Arc::new(element)));
    }
    root.children.push(Node::Raw("\n".into()));
    let mut text = String::new();
    root.change_each(&mut Element::settle);
    // A prefixed document's elements need the prefix they came with declared.
    if document.root().name.starts_with("svg:") {
        root.set("xmlns:svg", NAMESPACE);
    }
    root.write(&mut text);
    text.push('\n');
    Ok(text)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Landing {
    AsWritten(Vec2),
    Centred(Point),
}

fn natural_scale(root: &Element, page: Rect) -> f64 {
    let absolute = |name: &str| root.get(name).filter(|it| !it.contains('%')).and_then(|it| length(it, 0.0));
    let across = absolute("width").map(|width| width / page.width());
    let down = absolute("height").map(|height| height / page.height());
    match (across, down) {
        (Some(across), Some(down)) => across.min(down),
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => 1.0,
    }
}

fn has_foreign_entity(element: &Element) -> bool {
    let mut found = false;
    element.for_each(&mut |inner| {
        for child in &inner.children {
            let Node::Raw(raw) = child else { continue };
            if raw.starts_with('<') {
                continue;
            }
            found |= raw.split('&').skip(1).any(|after| {
                !["amp;", "lt;", "gt;", "quot;", "apos;", "#"].iter().any(|known| after.starts_with(known))
            });
        }
    });
    found
}

fn untangle(coming: &mut Element, document: &Document, shared: &HashSet<String>) {
    let taken = document.ids();
    let mut own_ids: HashSet<String> = HashSet::new();
    coming.for_each(&mut |element| own_ids.extend(element.id().map(str::to_owned)));
    let mut renamed: HashMap<String, String> = HashMap::new();
    for id in own_ids.iter().filter(|id| taken.contains(*id) && !shared.contains(*id)) {
        let fresh = (2..).map(|count| format!("{id}-{count}")).find(|fresh| {
            !taken.contains(fresh) && !own_ids.contains(fresh) && !renamed.values().any(|other| other == fresh)
        });
        renamed.extend(fresh.map(|fresh| (id.clone(), fresh)));
    }
    let theirs: String = sheet_texts(document.root()).iter().map(|sheet| sheet.text()).collect();
    let ours: String = sheet_texts(coming).iter().map(|sheet| sheet.text()).collect();
    let used = classes_in(&theirs);
    let clashing: HashMap<String, String> = classes_in(&ours)
        .into_iter()
        .filter(|class| used.contains(class))
        .filter_map(|class| {
            let fresh = (2..).map(|count| format!("{class}-{count}")).find(|fresh| !used.contains(fresh))?;
            Some((class, fresh))
        })
        .collect();
    // Two passes, so that a name just given is never mistaken for one still to change.
    for id in renamed.keys() {
        repoint(coming, id, &format!("\u{1}{id}"));
    }
    for (id, fresh) in &renamed {
        repoint(coming, &format!("\u{1}{id}"), fresh);
    }
    coming.change_each(&mut |element| {
        if let Some(fresh) = element.id().and_then(|id| renamed.get(id)).cloned() {
            element.set("id", &fresh);
        }
        if let Some(classes) = element.get("class") {
            let classes: Vec<&str> =
                classes.split_whitespace().map(|class| clashing.get(class).map_or(class, String::as_str)).collect();
            let classes = classes.join(" ");
            element.set("class", &classes);
        }
        if element.tag() == "style" {
            let text = element.text();
            let text = renamed
                .iter()
                .fold(text, |text, (id, fresh)| replace_name(&text, &format!("#{id}"), &format!("#{fresh}")));
            let text = clashing
                .iter()
                .fold(text, |text, (class, fresh)| replace_name(&text, &format!(".{class}"), &format!(".{fresh}")));
            element.children = vec![Node::Raw(escape_text(&text).into())];
        }
    });
}

pub fn import(
    drawing: &mut Drawing,
    text: &str,
    spot: Spot,
    landing: &Landing,
    together: Option<&str>,
) -> Outcome<Vec<Key>> {
    let coming = Document::parse(text).map_err(Refusal::BadDrawing)?;
    if has_foreign_entity(coming.root()) {
        return Err(Refusal::BadDrawing("its text uses names declared in its header".to_owned()));
    }
    let (parent, space, mut place) = resolve(drawing, spot)?;
    let back = inverse(space).ok_or(Refusal::NoSuchParent(parent))?;
    let page = coming.page();
    let shift = match landing {
        Landing::AsWritten(by) => Affine::translate(*by),
        Landing::Centred(at) => {
            Affine::translate(at.to_vec2())
                * Affine::scale(natural_scale(coming.root(), page))
                * Affine::translate(-page.center().to_vec2())
        }
    };
    let mut root = coming.root().renewed();
    root.change_each(&mut Element::settle);
    let host = drawing.document().clone();
    let same_sheets: HashSet<String> = sheet_texts(host.root()).iter().map(|sheet| sheet.text()).collect();
    let is_known_sheet = |element: &Element| element.tag() == "style" && same_sheets.contains(&element.text());
    fn drop_known(element: &mut Element, known: &impl Fn(&Element) -> bool) {
        element.children.retain(|node| node.element().is_none_or(|child| !known(child)));
        for child in &mut element.children {
            if let Node::Element(child) = child {
                drop_known(Arc::make_mut(child), known);
            }
        }
    }
    drop_known(&mut root, &is_known_sheet);
    let written = |element: &Element| {
        let mut out = String::new();
        element.write(&mut out);
        out
    };
    let shared: HashSet<String> = root
        .elements()
        .filter(|child| child.tag() == "defs")
        .flat_map(|defs| defs.elements())
        .filter_map(|defined| Some((defined.id()?, defined)))
        .filter(|(id, defined)| {
            host.by_id(id).is_some_and(|own| {
                let mut own = (*own).clone();
                own.change_each(&mut Element::settle);
                written(&own) == written(defined)
            })
        })
        .map(|(id, _)| id.to_owned())
        .collect();
    untangle(&mut root, &host, &shared);

    let sheets = Sheets::gather(&root);
    let mut drawn: Vec<Element> = Vec::new();
    let mut defined: Vec<Element> = Vec::new();
    let mut title = None;
    for child in root.elements() {
        match child.tag() {
            "title" => title = Some(child.text()),
            "desc" | "metadata" | "script" => {}
            "defs" => {
                let new = child.elements().filter(|it| it.id().is_none_or(|id| !shared.contains(id)));
                defined.extend(new.map(|it| (**it).clone()));
            }
            _ if Kind::of(child).is_some() => drawn.push((**child).clone()),
            tag if !tag.contains(':') => defined.push((**child).clone()),
            _ => {}
        }
    }
    if drawn.is_empty() {
        return Err(Refusal::BadDrawing("there's nothing in it to draw".to_owned()));
    }
    let handed: Vec<(&str, String)> =
        INHERITED.iter().filter_map(|name| Some((*name, own(&sheets, &root, name)?))).collect();
    let tops = match together {
        Some(name) => {
            let mut holder = Element::new("g").holding(drawn);
            handed.iter().for_each(|(name, value)| holder.set(name, value));
            let mut caption = Element::new("title");
            caption.set_text(title.as_deref().map(str::trim).filter(|title| !title.is_empty()).unwrap_or(name));
            holder.children.insert(0, Node::Element(Arc::new(caption)));
            set_transform(&mut holder, back * shift);
            vec![holder]
        }
        None => {
            for piece in &mut drawn {
                for (name, value) in &handed {
                    if own(&sheets, piece, name).is_none() {
                        set(&sheets, piece, name, Some(value));
                    }
                }
                place_in(piece, back);
            }
            drawn
        }
    };
    let host_spaces: HashMap<&str, &str> = spaces(host.root()).collect();
    let mut missing: Vec<(String, String)> = Vec::new();
    let mut differing: Vec<(String, String)> = Vec::new();
    for (name, value) in spaces(&root) {
        match host_spaces.get(name) {
            Some(known) if *known == value => {}
            Some(_) => differing.push((name.to_owned(), value.to_owned())),
            None => missing.push((name.to_owned(), value.to_owned())),
        }
    }
    drawing.change(|document| {
        let root = document.root().key;
        document.edit(root, |root| missing.iter().for_each(|(name, value)| root.set(name, value)));
        for mut element in defined {
            differing.iter().for_each(|(name, value)| element.set(name, value));
            document.define(element);
        }
        document.regather();
    });
    let mut made = Vec::new();
    for mut element in tops {
        differing.iter().for_each(|(name, value)| element.set(name, value));
        let key = element.key;
        put(drawing, parent, place, Arc::new(element))?;
        place = Place::After(key);
        made.push(key);
    }
    if together.is_none() && shift != Affine::IDENTITY {
        transform(drawing, &made, shift, false)?;
    }
    Ok(made)
}
