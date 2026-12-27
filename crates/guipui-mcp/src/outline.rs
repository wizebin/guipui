use std::collections::HashMap;

use guipui::access::{AccessNode, Role};
use guipui::id::NodeId;

use crate::json::{plainly, quoted};

const WORDS: usize = 200;
const ALL_WORDS: usize = 20_000;

pub(crate) struct Outline {
    pub lines: Vec<Line>,
    pub behind: usize,
}

pub(crate) struct Line {
    pub depth: usize,
    pub words: String,
    pub node: AccessNode,
}

impl Line {
    pub fn indented(&self) -> String {
        format!("{}{}", "  ".repeat(self.depth), self.words)
    }

    pub fn says(&self, sought: &str) -> bool {
        let node = &self.node;
        if node.private {
            return node.labelled && node.name.to_lowercase().contains(sought);
        }
        let name = (!node.tells).then_some(&node.name);
        let told = [name, node.text.as_ref(), node.value_text.as_ref(), node.description.as_ref()];
        told.into_iter().flatten().any(|words| words.to_lowercase().contains(sought))
    }
}

pub(crate) fn role_name(role: Role) -> String {
    if role == Role::Label {
        return "text".to_owned();
    }
    let mut name = String::new();
    for letter in format!("{role:?}").chars() {
        if letter.is_uppercase() && !name.is_empty() {
            name.push(' ');
        }
        name.extend(letter.to_lowercase());
    }
    name
}

pub(crate) fn full_id(id: NodeId) -> String {
    format!("{:016x}", id.0)
}

fn tail(id: NodeId) -> u32 {
    id.0 as u32
}

struct Ids(HashMap<u32, usize>);

impl Ids {
    fn of(tree: &[AccessNode]) -> Ids {
        let mut seen = HashMap::with_capacity(tree.len());
        for node in tree {
            *seen.entry(tail(node.id)).or_insert(0) += 1;
        }
        Ids(seen)
    }

    fn short(&self, id: NodeId) -> String {
        match self.0.get(&tail(id)) {
            Some(1) => format!("{:08x}", tail(id)),
            _ => full_id(id),
        }
    }
}

pub(crate) fn named<'a>(tree: &'a [AccessNode], id: &str) -> Result<&'a AccessNode, String> {
    let wanted = u64::from_str_radix(id, 16).map_err(|_| format!("{} isn't an id", quoted(id, 40)))?;
    let known = tree.iter().filter(|node| !node.private);
    let matches = |node: &&AccessNode| match id.len() {
        16 => node.id.0 == wanted,
        _ => u64::from(tail(node.id)) == wanted,
    };
    let mut found = known.filter(matches);
    match (found.next(), found.next()) {
        (Some(node), None) => Ok(node),
        (None, _) => Err(format!("nothing has the id {id} now; read the interface again")),
        _ => Err(format!("more than one element has the id {id}; read the interface again for longer ones")),
    }
}

pub(crate) fn title(node: &AccessNode) -> String {
    let role = if node.masked { "password".to_owned() } else { role_name(node.role) };
    match node.name.as_str() {
        "" => role,
        _ if node.tells => format!("{role} (private words)"),
        name => format!("{role} {}", quoted(name, WORDS)),
    }
}

fn offers(node: &AccessNode) -> Vec<String> {
    let can = [
        (node.pressable, "press"),
        (node.focusable, "focus"),
        (node.adjustable, "set_value"),
        (node.expanded == Some(false), "expand"),
        (node.expanded == Some(true), "collapse"),
        (node.submits, "submit"),
        (node.has_menu, "open_menu"),
        (node.dismissable, "dismiss"),
        (node.scrolling.is_some(), "scroll"),
    ];
    let own = node.actions.iter().map(|named| plainly(&named.name));
    can.into_iter().filter(|(can, _)| *can).map(|(_, name)| name.to_owned()).chain(own).collect()
}

/// Why nothing came of an action, with what would work there or on something inside it.
pub(crate) fn unsupported(tree: &[AccessNode], at: usize) -> String {
    let does = offers(&tree[at]);
    if !does.is_empty() {
        return format!("it doesn't do that; it does {}", does.join(", "));
    }
    let within = |mut place: usize| loop {
        match tree[place].parent {
            Some(parent) if parent == at => return true,
            Some(parent) => place = parent,
            None => return false,
        }
    };
    let ids = Ids::of(tree);
    let inside = (0..tree.len()).filter(|place| !tree[*place].private && tree[*place].pressable && within(*place));
    let named: Vec<String> =
        inside.take(3).map(|place| format!("{} [{}]", title(&tree[place]), ids.short(tree[place].id))).collect();
    match named.is_empty() {
        true => "it doesn't do anything".to_owned(),
        false => format!("it doesn't do anything itself; inside it, you can press {}", named.join(", ")),
    }
}

fn number(value: f32) -> String {
    format!("{}", (value * 1000.0).round() / 1000.0)
}

/// Whether its role already says it can be pressed.
fn presses(role: Role) -> bool {
    !matches!(role, Role::ListItem | Role::Cell | Role::Group | Role::Image | Role::Label | Role::Status)
}

fn worded(node: &AccessNode, ids: &Ids, whole: bool) -> String {
    let mut words = title(node);
    let mut add = |word: String| {
        words.push(' ');
        words.push_str(&word);
    };
    if node.role != Role::Label || !node.actions.is_empty() {
        add(format!("[{}]", ids.short(node.id)));
    }
    // What's in a canvas has no elements, so places in it are all a client can go by.
    if node.role == Role::Image && (node.focusable || node.has_menu) {
        let area = node.whole;
        add(format!("at={:.0},{:.0} size={:.0}x{:.0}", area.x, area.y, area.width, area.height));
    }
    if let Some(text) = &node.text {
        add(format!("text={}", quoted(text, if whole { ALL_WORDS } else { WORDS })));
    }
    if let Some(value) = node.value {
        add(format!("value={}", number(value)));
    }
    if let Some(value) = &node.value_text {
        add(format!("shown={}", quoted(value, WORDS)));
    }
    if let Some(range) = &node.range {
        add(format!("range={}..{} step={}", number(range.min), number(range.max), number(range.step)));
    }
    let states = [
        (node.checked == Some(true), "checked"),
        (node.checked == Some(false), "unchecked"),
        (node.selected == Some(true), "selected"),
        (node.expanded == Some(true), "expanded"),
        (node.expanded == Some(false), "collapsed"),
        (node.focused, "focused"),
        (node.disabled, "disabled"),
        (node.confirm, "needs-confirmation"),
        (node.blocked, "behind"),
        (node.pressable && !presses(node.role), "pressable"),
        (node.has_menu, "has-menu"),
        (node.modal && node.dismissable, "dismissable"),
        (node.rect.width <= 0.0 || node.rect.height <= 0.0, "out-of-view"),
    ];
    for (_, state) in states.into_iter().filter(|(on, _)| *on) {
        add(state.to_owned());
    }
    if let Some(level) = node.level {
        add(format!("level={level}"));
    }
    match (node.extent, node.cell, node.position) {
        (Some((rows, 1)), ..) => add(format!("rows={rows}")),
        (Some((rows, columns)), ..) => add(format!("rows={rows} columns={columns}")),
        (_, _, Some((position, of))) => add(format!("({position} of {of})")),
        (_, Some((row, column)), _) => add(format!("row={row} column={column}")),
        _ => {}
    }
    if let Some(scrolling) = node.scrolling.filter(|scrolling| scrolling.furthest.y > 0.0 || scrolling.furthest.x > 0.0)
    {
        let along = |name: &str, offset: f32, furthest: f32| {
            (furthest > 0.0).then(|| format!("scrolled-{name}={offset:.0}/{furthest:.0}"))
        };
        let across = along("x", scrolling.offset.x, scrolling.furthest.x);
        let down = along("y", scrolling.offset.y, scrolling.furthest.y);
        across.into_iter().chain(down).for_each(&mut add);
    }
    for action in &node.actions {
        let name = quoted(&action.name, WORDS);
        add(format!("action={name}({})", quoted(&action.description, WORDS)));
    }
    if let Some(description) = &node.description {
        add(format!("about={}", quoted(description, WORDS)));
    }
    words
}

pub(crate) fn outline(tree: Vec<AccessNode>, within: Option<NodeId>, behind: bool) -> Outline {
    let ids = Ids::of(&tree);
    let mut depths: Vec<Option<usize>> = Vec::with_capacity(tree.len());
    let mut held: Vec<bool> = Vec::with_capacity(tree.len());
    let mut hidden = 0;
    let mut lines = Vec::new();
    for node in tree {
        let inside = within.is_none_or(|within| node.id == within) || node.parent.is_some_and(|parent| held[parent]);
        held.push(inside);
        let above = node.parent.and_then(|parent| depths[parent]);
        let parent_private = node.private && node.parent.is_some_and(|parent| depths[parent].is_none());
        let depth = above.map_or(0, |above| above + 1);
        if !inside {
            depths.push(None);
            continue;
        }
        if node.blocked && !behind {
            // What's modal can be inside what it's over, and keeps its place without it.
            hidden += 1;
            depths.push(above);
            continue;
        }
        if node.private {
            depths.push(None);
            if node.labelled && !parent_private {
                let words = format!("private {}", title(&node));
                lines.push(Line { depth, words, node });
            }
            continue;
        }
        depths.push(Some(depth));
        let words = worded(&node, &ids, within == Some(node.id));
        lines.push(Line { depth, words, node });
    }
    Outline { lines, behind: hidden }
}

pub(crate) fn difference(before: &[String], after: &[String], most: usize) -> String {
    let count = |lines: &[String]| {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for line in lines {
            *counts.entry(line.clone()).or_default() += 1;
        }
        counts
    };
    let only = |lines: &[String], other: &[String], sign: char| -> Vec<String> {
        let mut others = count(other);
        let mut kept = Vec::new();
        for line in lines {
            match others.get_mut(line).filter(|left| **left > 0) {
                Some(left) => *left -= 1,
                None => kept.push(format!("{sign} {line}")),
            }
        }
        kept
    };
    let mut changed = only(before, after, '-');
    changed.extend(only(after, before, '+'));
    let more = changed.len().saturating_sub(most);
    changed.truncate(most);
    if more > 0 {
        changed.push(format!("({more} more lines changed; read the interface for the rest)"));
    }
    changed.join("\n")
}
