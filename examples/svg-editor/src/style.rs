use std::sync::Arc;

use crate::xml::Element;

pub const INHERITED: [&str; 17] = [
    "color",
    "fill",
    "fill-opacity",
    "fill-rule",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-opacity",
    "stroke-width",
    "text-anchor",
    "visibility",
];

#[derive(Clone, Debug, PartialEq)]
struct Selector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

impl Selector {
    fn parse(text: &str) -> Option<Selector> {
        let text = text.trim();
        if text.is_empty() || text.contains([' ', '>', '+', '~', ':', '[', '\n', '\t']) {
            return None;
        }
        let mut selector = Selector { tag: None, id: None, classes: Vec::new() };
        let mut rest = text;
        while !rest.is_empty() {
            let end = rest[1..].find(['.', '#']).map_or(rest.len(), |end| end + 1);
            let (part, after) = rest.split_at(end);
            match (part.strip_prefix('.'), part.strip_prefix('#')) {
                (Some(class), _) => selector.classes.push(class.to_owned()),
                (_, Some(id)) => selector.id = Some(id.to_owned()),
                _ if part == "*" => {}
                _ => selector.tag = Some(part.to_owned()),
            }
            rest = after;
        }
        Some(selector)
    }

    fn weight(&self) -> (bool, usize, bool) {
        (self.id.is_some(), self.classes.len(), self.tag.is_some())
    }

    fn accepts(&self, element: &Element) -> bool {
        let classes = element.get("class").unwrap_or_default();
        self.tag.as_deref().is_none_or(|tag| tag == element.tag())
            && self.id.as_deref().is_none_or(|id| Some(id) == element.id())
            && self.classes.iter().all(|class| classes.split_whitespace().any(|own| own == class))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheets {
    rules: Vec<(Selector, Arc<str>)>,
    all: String,
}

fn without_comments(css: &str) -> String {
    let mut kept = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        kept.push_str(&rest[..start]);
        rest = rest[start..].find("*/").map_or("", |end| &rest[start + end + 2..]);
    }
    kept.push_str(rest);
    kept
}

impl Sheets {
    pub fn gather(root: &Element) -> Sheets {
        let mut css = String::new();
        root.for_each(&mut |element| {
            if element.tag() == "style" {
                css.push_str(&element.text());
                css.push('\n');
            }
        });
        let css = without_comments(&css);
        let mut rules: Vec<(Selector, Arc<str>)> = Vec::new();
        let mut rest = css.as_str();
        while let Some(open) = rest.find('{') {
            let selectors = rest[..open].rsplit(';').next().unwrap_or_default().trim();
            let mut depth = 0;
            let end = rest[open..].char_indices().find_map(|(offset, letter)| {
                depth += i32::from(letter == '{') - i32::from(letter == '}');
                (depth == 0).then_some(open + offset)
            });
            let end = end.unwrap_or(rest.len());
            if !selectors.starts_with('@') {
                let body: Arc<str> = rest[open + 1..end].into();
                rules.extend(selectors.split(',').filter_map(Selector::parse).map(|selector| (selector, body.clone())));
            }
            rest = rest.get(end + 1..).unwrap_or_default();
        }
        rules.sort_by_key(|(selector, _)| selector.weight());
        Sheets { rules, all: css }
    }

    fn look(&self, element: &Element, name: &str) -> Option<String> {
        let mut found = None;
        for (selector, body) in &self.rules {
            if selector.accepts(element)
                && let Some(value) = declared(body, name)
            {
                found = Some(value.to_owned());
            }
        }
        found
    }

    fn mentions(&self, name: &str) -> bool {
        self.all.contains(name)
    }
}

fn declarations(style: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth, mut quote) = (Vec::new(), 0, 0_i32, None);
    for (at, letter) in style.char_indices() {
        match (quote, letter) {
            (Some(open), letter) => quote = Some(open).filter(|open| *open != letter),
            (None, '"' | '\'') => quote = Some(letter),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, ';') if depth <= 0 => {
                parts.push(&style[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&style[start..]);
    parts
}

fn halves(declaration: &str) -> Option<(&str, &str)> {
    let (name, value) = declaration.split_once(':')?;
    Some((name.trim(), value.trim()))
}

pub fn declared<'a>(style: &'a str, name: &str) -> Option<&'a str> {
    let found = declarations(style).into_iter().rev().filter_map(halves).find(|(own, _)| *own == name)?;
    Some(found.1.trim_end_matches("!important").trim_end())
}

fn declare(style: &str, name: &str, value: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut written = false;
    for part in declarations(style) {
        match (halves(part).is_some_and(|(own, _)| own == name), value) {
            (false, _) => parts.push(part.to_owned()),
            (true, Some(value)) if !written => {
                let lead = &part[..part.len() - part.trim_start().len()];
                parts.push(format!("{lead}{name}:{value}"));
                written = true;
            }
            _ => {}
        }
    }
    if let Some(value) = value.filter(|_| !written) {
        let last = parts.iter().rposition(|part| !part.trim().is_empty()).map_or(0, |last| last + 1);
        parts.insert(last, format!("{name}:{value}"));
        parts.retain(|part| !part.is_empty());
    }
    parts.join(";")
}

pub fn own(sheets: &Sheets, element: &Element, name: &str) -> Option<String> {
    let inline = element.get("style").and_then(|style| declared(style, name)).map(str::to_owned);
    inline.or_else(|| sheets.look(element, name)).or_else(|| element.get(name).map(str::to_owned))
}

pub fn resolved(sheets: &Sheets, trail: &[Arc<Element>], name: &str) -> Option<String> {
    let inherits = INHERITED.contains(&name);
    for element in trail.iter().rev() {
        match own(sheets, element, name) {
            Some(value) if value == "inherit" => {}
            Some(value) if value.eq_ignore_ascii_case("currentcolor") && name != "color" => {
                return Some(resolved(sheets, trail, "color").unwrap_or_else(|| "#000000".to_owned()));
            }
            Some(value) => return Some(value),
            None if inherits => {}
            None => return None,
        }
    }
    None
}

pub fn set(sheets: &Sheets, element: &mut Element, name: &str, value: Option<&str>) {
    let style = element.get("style").map(str::to_owned);
    let inline = style.as_deref().is_some_and(|style| declared(style, name).is_some());
    let beaten = value.is_some() && sheets.mentions(name);
    if inline || beaten {
        match declare(style.as_deref().unwrap_or_default(), name, value) {
            empty if empty.trim().is_empty() => element.unset("style"),
            changed => element.set("style", &changed),
        }
        if value.is_none() {
            element.unset(name);
        }
        return;
    }
    match value {
        Some(value) => element.set(name, value),
        None => element.unset(name),
    }
}

pub fn clear(sheets: &Sheets, element: &mut Element, name: &str, neutral: &str) {
    set(sheets, element, name, None);
    if own(sheets, element, name).is_some() {
        set(sheets, element, name, Some(neutral));
    }
}

pub fn linked(value: &str) -> Option<&str> {
    let inside = value.trim().strip_prefix("url(")?;
    let inside = &inside[..inside.find(')')?];
    inside.trim().trim_matches(['"', '\'']).strip_prefix('#')
}

pub fn link(id: &str) -> String {
    format!("url(#{id})")
}
