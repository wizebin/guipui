use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DEEPEST: usize = 200;
const LONGEST_ENTITY: usize = 1 << 16;

static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub u64);

impl Key {
    fn fresh() -> Key {
        Key(NEXT_KEY.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    before: Arc<str>,
    pub name: Arc<str>,
    equals: Arc<str>,
    quote: char,
    pub value: Arc<str>,
    raw: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub key: Key,
    pub name: Arc<str>,
    pub attributes: Vec<Attribute>,
    before_end: Arc<str>,
    self_closing: bool,
    pub children: Vec<Node>,
    closing: Arc<str>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Arc<Element>),
    Raw(Arc<str>),
}

impl Node {
    pub fn element(&self) -> Option<&Arc<Element>> {
        match self {
            Node::Element(element) => Some(element),
            Node::Raw(_) => None,
        }
    }

    pub fn is_blank(&self) -> bool {
        matches!(self, Node::Raw(raw) if raw.trim().is_empty())
    }
}

fn escape(value: &str, quote: char) -> Cow<'_, str> {
    if !value.contains(['&', '<', '\n', '\t', '\r', quote]) {
        return Cow::Borrowed(value);
    }
    let mut escaped = String::with_capacity(value.len() + 16);
    for letter in value.chars() {
        match letter {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '\n' => escaped.push_str("&#10;"),
            '\t' => escaped.push_str("&#9;"),
            '\r' => escaped.push_str("&#13;"),
            '"' if quote == '"' => escaped.push_str("&quot;"),
            '\'' if quote == '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    Cow::Owned(escaped)
}

pub fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Element {
    pub fn new(name: &str) -> Element {
        Element {
            key: Key::fresh(),
            name: name.into(),
            attributes: Vec::new(),
            before_end: "".into(),
            self_closing: true,
            children: Vec::new(),
            closing: "".into(),
        }
    }

    pub fn with(mut self, name: &str, value: impl AsRef<str>) -> Element {
        self.set(name, value.as_ref());
        self
    }

    pub fn holding(mut self, children: impl IntoIterator<Item = Element>) -> Element {
        self.children.extend(children.into_iter().map(|child| Node::Element(Arc::new(child))));
        self
    }

    /// The name without the prefix SVG itself may be using. Elements of other namespaces keep theirs.
    pub fn tag(&self) -> &str {
        self.name.strip_prefix("svg:").unwrap_or(&self.name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|attribute| &*attribute.name == name).map(|attribute| &*attribute.value)
    }

    pub fn id(&self) -> Option<&str> {
        self.get("id")
    }

    pub fn href(&self) -> Option<&str> {
        self.get("href").or_else(|| self.get("xlink:href"))
    }

    pub fn set(&mut self, name: &str, value: &str) {
        match self.attributes.iter_mut().find(|attribute| &*attribute.name == name) {
            Some(attribute) if &*attribute.value == value => {}
            Some(attribute) => {
                attribute.value = value.into();
                attribute.raw = None;
            }
            None => self.attributes.push(Attribute {
                before: " ".into(),
                name: name.into(),
                equals: "=".into(),
                quote: '"',
                value: value.into(),
                raw: None,
            }),
        }
    }

    pub fn unset(&mut self, name: &str) {
        self.attributes.retain(|attribute| &*attribute.name != name);
    }

    pub fn settle(&mut self) {
        self.attributes.iter_mut().for_each(|attribute| attribute.raw = None);
    }

    pub fn elements(&self) -> impl DoubleEndedIterator<Item = &Arc<Element>> {
        self.children.iter().filter_map(Node::element)
    }

    pub fn text(&self) -> String {
        let mut words = String::new();
        for child in &self.children {
            match child {
                Node::Element(element) => words.push_str(&element.text()),
                Node::Raw(raw) => match raw.strip_prefix("<![CDATA[") {
                    Some(data) => words.push_str(data.strip_suffix("]]>").unwrap_or(data)),
                    None if raw.starts_with('<') => {}
                    None => words.push_str(&decode(raw, &HashMap::new())),
                },
            }
        }
        words
    }

    pub fn set_text(&mut self, text: &str) {
        self.children = vec![Node::Raw(escape_text(text).into())];
    }

    pub fn write_open(&self, out: &mut String, empty: bool) {
        out.push('<');
        out.push_str(&self.name);
        for attribute in &self.attributes {
            out.push_str(&attribute.before);
            out.push_str(&attribute.name);
            out.push_str(&attribute.equals);
            out.push(attribute.quote);
            match &attribute.raw {
                Some(raw) => out.push_str(raw),
                None => out.push_str(&escape(&attribute.value, attribute.quote)),
            }
            out.push(attribute.quote);
        }
        out.push_str(&self.before_end);
        out.push_str(if empty { "/>" } else { ">" });
    }

    pub fn write_close(&self, out: &mut String) {
        out.push_str("</");
        out.push_str(&self.name);
        out.push_str(&self.closing);
        out.push('>');
    }

    pub fn write(&self, out: &mut String) {
        let empty = self.self_closing && self.children.is_empty();
        self.write_open(out, empty);
        if empty {
            return;
        }
        for child in &self.children {
            match child {
                Node::Element(element) => element.write(out),
                Node::Raw(raw) => out.push_str(raw),
            }
        }
        self.write_close(out);
    }

    pub fn shell(&self) -> Element {
        Element {
            key: self.key,
            name: self.name.clone(),
            attributes: self.attributes.clone(),
            before_end: self.before_end.clone(),
            self_closing: self.self_closing,
            children: Vec::new(),
            closing: self.closing.clone(),
        }
    }

    pub fn renewed(&self) -> Element {
        let mut copy = self.clone();
        copy.key = Key::fresh();
        for child in &mut copy.children {
            if let Node::Element(element) = child {
                *element = Arc::new(element.renewed());
            }
        }
        copy
    }

    pub fn for_each(&self, visit: &mut impl FnMut(&Element)) {
        visit(self);
        for child in self.elements() {
            child.for_each(visit);
        }
    }

    pub fn change_each(&mut self, change: &mut impl FnMut(&mut Element)) {
        change(self);
        for child in &mut self.children {
            if let Node::Element(element) = child {
                Arc::make_mut(element).change_each(change);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub prolog: Arc<str>,
    pub root: Arc<Element>,
    pub epilog: Arc<str>,
}

impl Tree {
    pub fn write(&self) -> String {
        let mut out = String::from(&*self.prolog);
        self.root.write(&mut out);
        out.push_str(&self.epilog);
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Malformed {
    pub line: usize,
    pub problem: &'static str,
}

impl std::fmt::Display for Malformed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} on line {}", self.problem, self.line)
    }
}

const MOST_EXPANDED: usize = 16 << 20;

fn decode<'a>(raw: &'a str, entities: &HashMap<String, String>) -> Cow<'a, str> {
    if !raw.contains('&') {
        return Cow::Borrowed(raw);
    }
    let mut decoded = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find(';') else { break };
        let name = &rest[1..end];
        let character = match name.strip_prefix('#') {
            Some(number) => match number.strip_prefix(['x', 'X']) {
                Some(digits) => u32::from_str_radix(digits, 16).ok(),
                None => number.parse().ok(),
            }
            .and_then(char::from_u32),
            None => match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => None,
            },
        };
        match (character, entities.get(name)) {
            (Some(character), _) => decoded.push(character),
            (None, Some(meaning)) if decoded.len() < LONGEST_ENTITY => decoded.push_str(meaning),
            _ => decoded.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    decoded.push_str(rest);
    Cow::Owned(decoded)
}

fn declared_entities(doctype: &str) -> HashMap<String, String> {
    let mut entities = HashMap::new();
    for declaration in doctype.split("<!ENTITY").skip(1) {
        let declaration = declaration.trim_start();
        let Some((name, rest)) = declaration.split_once(char::is_whitespace) else { continue };
        let rest = rest.trim_start();
        let Some(quote) = rest.chars().next().filter(|quote| matches!(quote, '"' | '\'')) else { continue };
        if let Some(end) = rest[1..].find(quote) {
            entities.insert(name.to_owned(), rest[1..=end].to_owned());
        }
    }
    entities
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    entities: HashMap<String, String>,
    expanded: usize,
}

fn is_name(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, ':' | '_' | '-' | '.') || !letter.is_ascii()
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn fail<T>(&self, problem: &'static str) -> Result<T, Malformed> {
        let at = self.at.min(self.text.len());
        Err(Malformed { line: self.text.as_bytes()[..at].iter().filter(|byte| **byte == b'\n').count() + 1, problem })
    }

    fn while_true(&mut self, accepts: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|letter| !accepts(letter)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    fn through(&mut self, mark: &str, problem: &'static str) -> Result<&'a str, Malformed> {
        let rest = self.rest();
        let Some(end) = rest.find(mark) else { return self.fail(problem) };
        self.at += end + mark.len();
        Ok(&rest[..end + mark.len()])
    }

    fn doctype(&mut self) -> Result<(), Malformed> {
        let start = self.at;
        let mut inside = false;
        let mut quote = None;
        for (offset, letter) in self.rest().char_indices() {
            match (quote, letter) {
                (Some(open), letter) => quote = Some(open).filter(|open| *open != letter),
                (None, '"' | '\'') => quote = Some(letter),
                (None, '[') => inside = true,
                (None, ']') => inside = false,
                (None, '>') if !inside => {
                    self.at += offset + 1;
                    self.entities = declared_entities(&self.text[start..self.at]);
                    return Ok(());
                }
                _ => {}
            }
        }
        self.fail("the document type never ends")
    }

    fn miscellany(&mut self) -> Result<&'a str, Malformed> {
        let start = self.at;
        loop {
            self.while_true(|letter| letter.is_whitespace() || letter == '\u{feff}');
            let rest = self.rest();
            if rest.starts_with("<!--") {
                self.through("-->", "a comment never ends")?;
            } else if rest.starts_with("<?") {
                self.through("?>", "an instruction never ends")?;
            } else if rest.starts_with("<!DOCTYPE") {
                self.doctype()?;
            } else {
                return Ok(&self.text[start..self.at]);
            }
        }
    }

    fn open(&mut self) -> Result<Element, Malformed> {
        self.at += 1;
        let name = self.while_true(is_name);
        if name.is_empty() {
            return self.fail("there's a stray <");
        }
        let mut element = Element::new(name);
        loop {
            let before = self.while_true(char::is_whitespace);
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.at += 2;
                element.before_end = before.into();
                return Ok(element);
            }
            if rest.starts_with('>') {
                self.at += 1;
                element.before_end = before.into();
                element.self_closing = false;
                return Ok(element);
            }
            let name = self.while_true(is_name);
            if name.is_empty() || before.is_empty() {
                return self.fail("a tag is malformed");
            }
            if element.get(name).is_some() {
                return self.fail("an attribute is given twice");
            }
            let equals = self.while_true(|letter| letter == '=' || letter.is_whitespace());
            let quote = self.rest().chars().next().filter(|quote| matches!(quote, '"' | '\''));
            let (Some(quote), "=") = (quote, equals.trim()) else {
                return self.fail("an attribute has no quoted value");
            };
            self.at += 1;
            let raw = self.while_true(|letter| letter != quote);
            if self.rest().is_empty() {
                return self.fail("an attribute's quote never closes");
            }
            self.at += 1;
            let value = decode(raw, &self.entities);
            self.expanded += value.len().saturating_sub(raw.len());
            if self.expanded > MOST_EXPANDED {
                return self.fail("its entities stand for too much");
            }
            let differs = value != raw || escape(&value, quote) != raw;
            element.attributes.push(Attribute {
                before: before.into(),
                name: name.into(),
                equals: equals.into(),
                quote,
                raw: differs.then(|| raw.into()),
                value: value.into(),
            });
        }
    }

    fn tree(&mut self) -> Result<Element, Malformed> {
        let mut open: Vec<Element> = Vec::new();
        loop {
            let rest = self.rest();
            let finished = if rest.is_empty() {
                return self.fail("the file ends before the drawing does");
            } else if rest.starts_with("</") {
                self.at += 2;
                let name = self.while_true(is_name);
                let closing = self.while_true(char::is_whitespace);
                let Some(mut element) = open.pop().filter(|element| *element.name == *name) else {
                    return self.fail("a closing tag doesn't match");
                };
                if !self.rest().starts_with('>') {
                    return self.fail("a closing tag never ends");
                }
                self.at += 1;
                element.closing = closing.into();
                Some(element)
            } else if rest.starts_with("<!--") {
                self.raw(&mut open, "-->")?
            } else if rest.starts_with("<![CDATA[") {
                self.raw(&mut open, "]]>")?
            } else if rest.starts_with("<?") {
                self.raw(&mut open, "?>")?
            } else if rest.starts_with('<') {
                let element = self.open()?;
                if element.self_closing {
                    Some(element)
                } else if open.len() >= DEEPEST {
                    return self.fail("things are nested too deeply");
                } else {
                    open.push(element);
                    None
                }
            } else {
                let raw = self.while_true(|letter| letter != '<');
                if let Some(parent) = open.last_mut() {
                    parent.children.push(Node::Raw(raw.into()));
                }
                None
            };
            if let Some(element) = finished {
                match open.last_mut() {
                    Some(parent) => parent.children.push(Node::Element(Arc::new(element))),
                    None => return Ok(element),
                }
            }
        }
    }

    fn raw(&mut self, open: &mut [Element], end: &str) -> Result<Option<Element>, Malformed> {
        let raw = self.through(end, "a comment, data section or instruction never ends")?;
        if let Some(parent) = open.last_mut() {
            parent.children.push(Node::Raw(raw.into()));
        }
        Ok(None)
    }
}

pub fn parse(text: &str) -> Result<Tree, Malformed> {
    let mut reader = Reader { text, at: 0, entities: HashMap::new(), expanded: 0 };
    let prolog = reader.miscellany()?;
    if !reader.rest().starts_with('<') {
        return reader.fail("this isn't XML");
    }
    let root = reader.tree()?;
    let epilog = reader.miscellany()?;
    if !reader.rest().is_empty() {
        return reader.fail("there's something after the end of the drawing");
    }
    Ok(Tree { prolog: prolog.into(), root: Arc::new(root), epilog: epilog.into() })
}
