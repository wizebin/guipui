use std::collections::HashSet;
use std::sync::Arc;

use kurbo::Rect;

use crate::style::{Sheets, linked};
use crate::values::{length, number};
use crate::xml::{Element, Key, Node, Tree, parse};

pub const NAMESPACE: &str = "http://www.w3.org/2000/svg";
const INDENT: &str = "  ";

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub tree: Tree,
    pub sheets: Arc<Sheets>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Before(Key),
    After(Key),
    First,
    Last,
}

fn locate(element: &Element, key: Key, steps: &mut Vec<usize>) -> bool {
    if element.key == key {
        return true;
    }
    for (index, child) in element.children.iter().enumerate() {
        if let Node::Element(child) = child {
            steps.push(index);
            if locate(child, key, steps) {
                return true;
            }
            steps.pop();
        }
    }
    false
}

fn locate_all(element: &Element, wanted: &HashSet<Key>, steps: &mut Vec<usize>, found: &mut Vec<Vec<usize>>) {
    if wanted.contains(&element.key) {
        found.push(steps.clone());
    }
    for (index, child) in element.children.iter().enumerate() {
        if let Node::Element(child) = child {
            steps.push(index);
            locate_all(child, wanted, steps, found);
            steps.pop();
        }
    }
}

fn descend<'a>(root: &'a mut Arc<Element>, steps: &[usize]) -> Option<&'a mut Element> {
    let mut element = Arc::make_mut(root);
    for step in steps {
        let Some(Node::Element(child)) = element.children.get_mut(*step) else { return None };
        element = Arc::make_mut(child);
    }
    Some(element)
}

pub fn url_ids(value: &str) -> Vec<String> {
    let starts = value.match_indices("url(").map(|(at, _)| at);
    starts.filter_map(|at| linked(&value[at..])).map(str::to_owned).collect()
}

pub fn mentioned_ids(element: &Element) -> Vec<String> {
    let mut ids = Vec::new();
    element.for_each(&mut |inner| {
        for attribute in &inner.attributes {
            match &*attribute.name {
                "href" | "xlink:href" => ids.extend(attribute.value.strip_prefix('#').map(str::to_owned)),
                _ => ids.extend(url_ids(&attribute.value)),
            }
        }
    });
    ids
}

pub fn repoint(element: &mut Element, from: &str, to: &str) {
    let (bare, wanted) = (format!("#{from}"), format!("#{to}"));
    let urls = [format!("url(#{from})"), format!("url('#{from}')"), format!("url(\"#{from}\")")];
    element.change_each(&mut |inner| {
        let mut changes: Vec<(Arc<str>, String)> = Vec::new();
        for attribute in &inner.attributes {
            let href = matches!(&*attribute.name, "href" | "xlink:href");
            if href && *attribute.value == *bare {
                changes.push((attribute.name.clone(), wanted.clone()));
            } else if urls.iter().any(|url| attribute.value.contains(url)) {
                let changed = urls
                    .iter()
                    .fold(attribute.value.to_string(), |value, url| value.replace(url, &format!("url({wanted})")));
                changes.push((attribute.name.clone(), changed));
            }
        }
        for (name, value) in changes {
            inner.set(&name, &value);
        }
    });
}

impl Document {
    pub fn parse(text: &str) -> Result<Document, String> {
        let tree = parse(text).map_err(|problem| problem.to_string())?;
        if tree.root.tag() != "svg" {
            return Err("it isn't an SVG drawing".to_owned());
        }
        Ok(Document::of(tree))
    }

    fn of(tree: Tree) -> Document {
        let sheets = Arc::new(Sheets::gather(&tree.root));
        Document { tree, sheets }
    }

    pub fn read(bytes: &[u8]) -> Result<Document, String> {
        if bytes.starts_with(&[0x1f, 0x8b]) {
            return Err("compressed SVG (.svgz) isn't supported".to_owned());
        }
        Document::parse(std::str::from_utf8(bytes).map_err(|_| "it isn't UTF-8 text".to_owned())?)
    }

    pub fn blank(width: f64, height: f64) -> Document {
        let (width, height) = (number(width), number(height));
        let mut root = Element::new("svg")
            .with("xmlns", NAMESPACE)
            .with("width", &width)
            .with("height", &height)
            .with("viewBox", format!("0 0 {width} {height}"));
        root.children = vec![Node::Raw("\n".into())];
        Document::of(Tree { prolog: "".into(), root: Arc::new(root), epilog: "\n".into() })
    }

    pub fn write(&self) -> String {
        self.tree.write()
    }

    pub fn root(&self) -> &Arc<Element> {
        &self.tree.root
    }

    pub fn regather(&mut self) {
        self.sheets = Arc::new(Sheets::gather(&self.tree.root));
    }

    pub fn page(&self) -> Rect {
        let root = self.root();
        let given: Vec<f64> =
            svgtypes::NumberListParser::from(root.get("viewBox").unwrap_or_default()).flatten().collect();
        if let [left, top, width, height] = given[..]
            && width > 0.0
            && height > 0.0
            && (left + top + width + height).is_finite()
        {
            return Rect::new(left, top, left + width, top + height);
        }
        let side = |name: &str, usual: f64| {
            let absolute = root.get(name).filter(|value| !value.contains('%'));
            absolute.and_then(|value| length(value, 0.0)).filter(|side| *side > 0.0).unwrap_or(usual)
        };
        Rect::new(0.0, 0.0, side("width", 300.0), side("height", 150.0))
    }

    pub fn trail(&self, key: Key) -> Vec<Arc<Element>> {
        let mut steps = Vec::new();
        if !locate(self.root(), key, &mut steps) {
            return Vec::new();
        }
        let mut trail = vec![self.root().clone()];
        for step in steps {
            let Some(child) = trail.last().and_then(|last| last.children.get(step)?.element().cloned()) else { break };
            trail.push(child);
        }
        trail
    }

    pub fn find(&self, key: Key) -> Option<Arc<Element>> {
        self.trail(key).pop()
    }

    pub fn parent(&self, key: Key) -> Option<Arc<Element>> {
        let mut trail = self.trail(key);
        trail.pop()?;
        trail.pop()
    }

    pub fn by_id(&self, id: &str) -> Option<Arc<Element>> {
        fn search(element: &Arc<Element>, id: &str) -> Option<Arc<Element>> {
            if element.id() == Some(id) {
                return Some(element.clone());
            }
            element.elements().find_map(|child| search(child, id))
        }
        search(self.root(), id)
    }

    pub fn edit<Changed>(&mut self, key: Key, change: impl FnOnce(&mut Element) -> Changed) -> Option<Changed> {
        let mut steps = Vec::new();
        locate(&self.tree.root, key, &mut steps).then_some(())?;
        descend(&mut self.tree.root, &steps).map(change)
    }

    pub fn edit_all(&mut self, keys: &HashSet<Key>, mut change: impl FnMut(&mut Element)) {
        let mut found = Vec::new();
        locate_all(&self.tree.root, keys, &mut Vec::new(), &mut found);
        for steps in found {
            if let Some(element) = descend(&mut self.tree.root, &steps) {
                change(element);
            }
        }
    }

    pub fn take(&mut self, key: Key) -> Option<Arc<Element>> {
        let mut steps = Vec::new();
        locate(&self.tree.root, key, &mut steps).then_some(())?;
        let last = steps.pop()?;
        let parent = descend(&mut self.tree.root, &steps)?;
        let Node::Element(taken) = parent.children.remove(last) else { return None };
        if let Some(before) = last.checked_sub(1).filter(|before| parent.children[*before].is_blank()) {
            let neat = parent.children.get(last).is_none_or(Node::is_blank);
            if neat {
                parent.children.remove(before);
            }
        }
        Some(taken)
    }

    pub fn put(&mut self, parent: Key, place: Place, element: Arc<Element>) -> bool {
        let mut steps = Vec::new();
        if !locate(&self.tree.root, parent, &mut steps) {
            return false;
        }
        let depth = steps.len();
        let dressed = match self.tree.root.name.starts_with("svg:") {
            true => {
                let mut prefixed = (*element).clone();
                prefixed.change_each(&mut |inner| {
                    if !inner.name.contains(':') {
                        inner.name = format!("svg:{}", inner.name).into();
                    }
                });
                Arc::new(prefixed)
            }
            false => element,
        };
        let spaced = self.tree.root.children.iter().any(Node::is_blank);
        let Some(parent) = descend(&mut self.tree.root, &steps) else { return false };
        let sibling = |key: Key| {
            parent.children.iter().position(|child| child.element().is_some_and(|element| element.key == key))
        };
        let end = match parent.children.last() {
            Some(last) if last.is_blank() => parent.children.len() - 1,
            _ => parent.children.len(),
        };
        let at = match place {
            Place::Before(key) => sibling(key).map(|at| match at.checked_sub(1) {
                Some(before) if parent.children[before].is_blank() => before,
                _ => at,
            }),
            Place::After(key) => sibling(key).map(|at| at + 1),
            Place::First => Some(0),
            Place::Last => Some(end),
        };
        let at = at.unwrap_or(end);
        parent.children.insert(at, Node::Element(dressed));
        if spaced {
            let neighbour = parent.children.iter().enumerate().find_map(|(index, child)| match child {
                Node::Raw(raw) if child.is_blank() && index + 1 < parent.children.len() => Some(raw.clone()),
                _ => None,
            });
            let lead = neighbour.unwrap_or_else(|| format!("\n{}", INDENT.repeat(depth + 1)).into());
            parent.children.insert(at, Node::Raw(lead));
            if parent.children.last().is_some_and(|last| last.element().is_some()) {
                parent.children.push(Node::Raw(format!("\n{}", INDENT.repeat(depth)).into()));
            }
        }
        true
    }

    pub fn ids(&self) -> HashSet<String> {
        let mut ids = HashSet::new();
        self.root().for_each(&mut |element| ids.extend(element.id().map(str::to_owned)));
        ids
    }

    pub fn fresh_id(&self, stem: &str) -> String {
        let taken = self.ids();
        (1..).map(|count| format!("{stem}{count}")).find(|id| !taken.contains(id)).unwrap_or_default()
    }

    pub fn uses_of(&self, id: &str) -> usize {
        mentioned_ids(self.root()).iter().filter(|mentioned| *mentioned == id).count()
    }

    pub fn defs(&mut self) -> Key {
        if let Some(defs) = self.root().elements().find(|child| child.tag() == "defs") {
            return defs.key;
        }
        let defs = Arc::new(Element::new("defs"));
        let (key, root) = (defs.key, self.root().key);
        let early = self.root().elements().take_while(|child| matches!(child.tag(), "title" | "desc" | "metadata"));
        let place = early.last().map_or(Place::First, |last| Place::After(last.key));
        self.put(root, place, defs);
        key
    }

    pub fn define(&mut self, element: Element) {
        let defs = self.defs();
        self.put(defs, Place::Last, Arc::new(element));
    }

    pub fn forget(&mut self, id: &str) {
        let Some(element) = self.by_id(id).filter(|_| self.uses_of(id) == 0) else { return };
        let defined = self.trail(element.key).iter().any(|above| above.tag() == "defs");
        if defined {
            self.take(element.key);
        }
    }
}
