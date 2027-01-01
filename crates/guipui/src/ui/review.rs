//! What's wrong with how a page is laid out: cut off, out of reach, over something else, or gone at another size.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{Debug, Display, Formatter};
use std::iter::successors;

use crate::access::{AccessNode, Role, access_tree};
use crate::geometry::{Axis, Rect, Size};
use crate::id::NodeId;
use crate::paint::display::transforms;
use crate::paint::projection::Projection;
use crate::style::TextAlign;
use crate::ui::Ui;
use crate::ui::layout::{Content, Node};

/// Less than this is taken to be from rounding.
const SLACK: f32 = 2.0;
const PASSES: usize = 32;
const AXES: [Axis; 2] = [Axis::Horizontal, Axis::Vertical];

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Flaw {
    /// None of it can be seen, however it's scrolled.
    Unseen,
    /// This much of it can't be seen, across and down, however it's scrolled.
    Cut(Size),
    /// It goes this far past the edge of the box it's drawn in.
    SticksOut(Size),
    /// Its words need this much more room than it has.
    Squeezed(Size),
    /// They're partly in the same place, or words are over words.
    Overlaps(String),
    /// Something else takes a press in the middle of it, or is painted over its words.
    Covered(String),
    /// It can be used, and has no name for a screen reader.
    Nameless,
    /// It's there at another of the sizes.
    Missing,
    /// What's shown goes on changing by itself.
    Restless,
}

/// Something found by `review`. Both `{}` and `{:?}` put it in words.
#[derive(Clone, PartialEq)]
pub struct Problem {
    pub flaw: Flaw,
    /// Its role and its name, or its key.
    pub what: String,
    pub key: Option<String>,
    pub rect: Rect,
    /// How large the interface was.
    pub size: Size,
}

impl Display for Problem {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let Problem { flaw, what, key, rect, size } = self;
        write!(formatter, "at {}×{}, {what}", size.width, size.height)?;
        if let Some(key) = key {
            write!(formatter, " (key {key:?})")?;
        }
        let over = |by: &Size| match (by.width > SLACK, by.height > SLACK) {
            (true, true) => format!("{:.0} across and {:.0} down", by.width, by.height),
            (true, false) => format!("{:.0} across", by.width),
            _ => format!("{:.0} down", by.height),
        };
        match flaw {
            Flaw::Unseen => write!(formatter, " can't be seen")?,
            Flaw::Cut(by) => write!(formatter, " is cut off by {}", over(by))?,
            Flaw::SticksOut(by) => write!(formatter, " sticks out of its box by {}", over(by))?,
            Flaw::Squeezed(by) => write!(formatter, " has words too large for it by {}", over(by))?,
            Flaw::Overlaps(other) => write!(formatter, " overlaps {other}")?,
            Flaw::Covered(other) => write!(formatter, " is covered by {other}")?,
            Flaw::Nameless => write!(formatter, " has no name")?,
            Flaw::Missing => return write!(formatter, " is missing"),
            Flaw::Restless => return write!(formatter, " never comes to rest"),
        }
        write!(formatter, ", {:.0}×{:.0} at {:.0}, {:.0}", rect.width, rect.height, rect.x, rect.y)
    }
}

impl Debug for Problem {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self}")
    }
}

type Thing = (String, Option<String>);

/// What was found at one size, for `together`.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    size: Size,
    problems: Vec<Problem>,
    /// What can be used, and headings, other than in lists.
    there: BTreeMap<Thing, Rect>,
}

/// All that's wrong at each size, and what's there at one and not at another.
pub fn together(all: &[Seen]) -> Vec<Problem> {
    let mut things: BTreeMap<&Thing, &Rect> = BTreeMap::new();
    for (thing, rect) in all.iter().flat_map(|seen| &seen.there) {
        things.entry(thing).or_insert(rect);
    }
    let mut problems = Vec::new();
    for seen in all {
        problems.extend(seen.problems.iter().cloned());
        let gone = things.iter().filter(|(thing, _)| !seen.there.contains_key(**thing));
        problems.extend(gone.map(|((what, key), rect)| Problem {
            flaw: Flaw::Missing,
            what: what.clone(),
            key: key.clone(),
            rect: **rect,
            size: seen.size,
        }));
    }
    problems
}

/// Where something can be brought by scrolling, and what of it can't be.
struct Reach {
    shown: Rect,
    cut: Size,
    out: Size,
}

fn is_used(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Checkbox
            | Role::Switch
            | Role::Slider
            | Role::TextInput
            | Role::Tab
            | Role::MenuItem
            | Role::Link
            | Role::Radio
            | Role::ComboBox
            | Role::SpinButton
    )
}

fn named(access: &AccessNode) -> String {
    let role = format!("{:?}", access.role).to_lowercase();
    if access.name.is_empty() { format!("a {role}") } else { format!("{role} {:?}", access.name) }
}

fn is_control<M>(node: &Node<M>) -> bool {
    node.takes_press() && !node.only_scrolls()
}

fn has_words<M>(node: &Node<M>) -> bool {
    matches!(&node.content, Content::Text(content) if !content.text.trim().is_empty())
}

fn is_boxed<M>(node: &Node<M>) -> bool {
    let paint = &node.paint;
    let filled = paint.background.is_some_and(|color| color.alpha > 0.0) || paint.gradient.is_some();
    filled || paint.border.is_some_and(|border| border.width > 0.0 && border.colors.top.alpha > 0.0)
}

fn beyond(rect: &Rect, around: &Rect, axis: Axis) -> f32 {
    let before = (axis.start(around) - axis.start(rect)).max(0.0);
    (before + (axis.end(rect) - axis.end(around)).max(0.0)).min(axis.main(rect.size()))
}

fn moved_along(rect: &Rect, axis: Axis, start: f32, length: f32) -> Rect {
    match axis {
        Axis::Horizontal => Rect { x: start, width: length, ..*rect },
        Axis::Vertical => Rect { y: start, height: length, ..*rect },
    }
}

fn kept_along(rect: &Rect, around: &Rect, axis: Axis) -> Rect {
    let start = axis.start(rect).max(axis.start(around));
    moved_along(rect, axis, start, (axis.end(rect).min(axis.end(around)) - start).max(0.0))
}

fn add_along(size: &mut Size, axis: Axis, amount: f32) {
    match axis {
        Axis::Horizontal => size.width += amount,
        Axis::Vertical => size.height += amount,
    }
}

fn matters(size: Size) -> bool {
    size.width > SLACK || size.height > SLACK
}

fn holds(outer: &Rect, inner: &Rect) -> bool {
    !AXES.into_iter().any(|axis| beyond(inner, outer, axis) > SLACK)
}

impl<M: Clone + 'static> Ui<M> {
    /// What's wrong with how everything is laid out at this size, scrolled to or not: what's cut off or out of reach, over
    /// something else or too small for its words, and what can be used without having a name.
    ///
    /// Behind a dialog nothing is looked at. What's moved or turned by a `motion` or a `transform` is only looked at for its name,
    /// so let what moves into place get there first.
    ///
    /// Needs the `testing` feature.
    pub fn review(&mut self) -> Vec<Problem> {
        self.look_over().problems
    }

    /// As `review`, at each of these sizes, and what's there at one and missing at another. It's back at its own size after.
    ///
    /// Needs the `testing` feature.
    pub fn review_at(&mut self, sizes: impl IntoIterator<Item = Size>) -> Vec<Problem> {
        let own = self.size;
        let mut all = Vec::new();
        for size in sizes {
            self.resize(size);
            all.push(self.look_over());
        }
        self.resize(own);
        together(&all)
    }

    /// Whether all of it is in sight as things are, with nothing scrolled and nothing over it.
    ///
    /// Needs the `testing` feature.
    pub fn in_view(&mut self, key: &str) -> bool {
        self.refresh();
        let Some(id) = self.layout.find(key).map(|node| node.id) else { return false };
        let index = self.layout.index[&id];
        let shown = self.layout.nodes[index].visible_rect();
        let whole = holds(&shown, &self.layout.nodes[index].rect) && !shown.is_empty() && self.is_shown(index);
        whole && self.over(index).is_none()
    }

    /// Needs the `testing` feature.
    pub fn look_over(&mut self) -> Seen {
        // What an effect changes comes with the next pass, so one change can take a few.
        let rests = (0..PASSES).any(|_| !self.settle());
        let tree = access_tree(&self.layout, self.focus);
        let known: HashMap<NodeId, usize> = tree.iter().enumerate().map(|(place, access)| (access.id, place)).collect();
        let scope = self.scope();
        let in_scope = |index: usize| scope.is_none_or(|scope| self.layout.is_within(index, scope));
        let what = |index: usize| self.said_of(index, &tree, &known);
        let problem = |index: usize, flaw: Flaw| {
            let node = &self.layout.nodes[index];
            Problem { flaw, what: what(index), key: node.key.clone(), rect: node.rect, size: self.size }
        };
        let mut problems = Vec::new();
        if !rests {
            let (what, rect) = ("the page".to_owned(), Rect::new(0.0, 0.0, self.size.width, self.size.height));
            problems.push(Problem { flaw: Flaw::Restless, what, key: None, rect, size: self.size });
        }
        let subjects: Vec<usize> = self.subjects().into_iter().filter(|index| in_scope(*index)).collect();
        let mut told: BTreeSet<usize> = BTreeSet::new();
        for index in subjects.iter().copied() {
            if self.chain_of(index).skip(1).any(|above| told.contains(&above)) {
                continue;
            }
            let flaws = self.flaws_of(index, &what);
            if flaws.iter().any(|flaw| !matches!(flaw, Flaw::Squeezed(_))) {
                told.insert(index);
            }
            problems.extend(flaws.into_iter().map(|flaw| problem(index, flaw)));
        }
        for (one, other) in self.overlapping(&subjects, &told) {
            problems.push(problem(one, Flaw::Overlaps(what(other))));
        }
        let mut there = BTreeMap::new();
        for access in &tree {
            let index = self.layout.index[&access.id];
            if !in_scope(index) {
                continue;
            }
            if is_used(access.role) && access.name.trim().is_empty() {
                problems.push(problem(index, Flaw::Nameless));
            }
            let listed = self.chain_of(index).any(|above| self.layout.nodes[above].cell.is_some());
            if !listed && (is_used(access.role) || access.role == Role::Heading) {
                there.insert((named(access), access.key.clone()), access.whole);
            }
        }
        Seen { size: self.size, problems, there }
    }

    /// It and what it's drawn in, from the inside.
    fn chain_of(&self, index: usize) -> impl Iterator<Item = usize> {
        successors(Some(index), |index| self.layout.nodes[*index].drawn_in())
    }

    fn said_of(&self, index: usize, tree: &[AccessNode], known: &HashMap<NodeId, usize>) -> String {
        let node = &self.layout.nodes[index];
        if let Some(place) = known.get(&node.id) {
            return named(&tree[*place]);
        }
        match (node.text(), &node.key) {
            (Some(text), _) => format!("text {text:?}"),
            (None, Some(key)) => format!("{key:?}"),
            (None, None) => "an element".to_owned(),
        }
    }

    /// What's read or used, where it was laid out.
    fn subjects(&self) -> Vec<usize> {
        let moved = self.with_interaction(|interaction| transforms(&self.layout, interaction));
        let still = |index: usize| moved.as_ref().is_none_or(|moved| moved[index] == Projection::IDENTITY);
        let hidden = |index: usize| self.layout.nodes[index].semantics.as_ref().is_some_and(|said| said.hidden);
        let counts = |(index, node): &(usize, &Node<M>)| {
            (is_control(node) || has_words(node)) && still(*index) && !self.chain_of(*index).any(hidden)
        };
        self.layout.nodes.iter().enumerate().filter(counts).map(|(index, _)| index).collect()
    }

    fn reach_of(&self, index: usize) -> Reach {
        let nodes = &self.layout.nodes;
        let mut shown = nodes[index].rect;
        let (mut cut, mut out) = (Size::ZERO, Size::ZERO);
        let mut from = index;
        let mut laid_over = self.tree.is_laid_over(nodes[index].id);
        while let Some(around) = nodes[from].drawn_in() {
            let node = &nodes[around];
            for axis in AXES {
                let pinned = match axis {
                    Axis::Horizontal => nodes[from].pinned_x,
                    Axis::Vertical => nodes[from].pinned_y,
                };
                if let Some(track) = node.track(axis).filter(|_| !pinned) {
                    let (near, view) = (axis.start(&track.viewport), axis.main(track.viewport.size()));
                    let start = axis.start(&shown) - near + track.offset as f32;
                    let end = start + axis.main(shown.size());
                    let kept = (end.min(track.content as f32) - start.max(0.0)).max(0.0);
                    add_along(&mut cut, axis, end - start - kept);
                    let length = kept.min(view);
                    let at = (axis.start(&shown) - near).clamp(0.0, (view - length).max(0.0));
                    shown = moved_along(&shown, axis, near + at, length);
                    continue;
                }
                let past = beyond(&shown, &node.rect, axis);
                if node.gist.clips {
                    add_along(&mut cut, axis, past);
                    shown = kept_along(&shown, &node.rect, axis);
                } else if is_boxed(node) && !laid_over && axis.main(out) == 0.0 {
                    add_along(&mut out, axis, past);
                }
            }
            laid_over |= self.tree.is_laid_over(node.id);
            from = around;
        }
        let window = Rect::new(0.0, 0.0, self.size.width, self.size.height);
        for axis in AXES {
            add_along(&mut cut, axis, beyond(&shown, &window, axis));
            shown = kept_along(&shown, &window, axis);
        }
        Reach { shown, cut, out }
    }

    fn flaws_of(&self, index: usize, what: &impl Fn(usize) -> String) -> Vec<Flaw> {
        let node = &self.layout.nodes[index];
        let Reach { shown, cut, out } = self.reach_of(index);
        if shown.is_empty() {
            return vec![Flaw::Unseen];
        }
        let squeezed = self.squeezed(node);
        let found = [
            matters(cut).then_some(Flaw::Cut(cut)),
            (!matters(cut) && matters(out)).then_some(Flaw::SticksOut(out)),
            matters(squeezed).then_some(Flaw::Squeezed(squeezed)),
            self.over(index).filter(|over| self.stays_over(*over, index)).map(|over| Flaw::Covered(what(over))),
        ];
        found.into_iter().flatten().collect()
    }

    fn squeezed(&self, node: &Node<M>) -> Size {
        let Content::Text(content) = &node.content else { return Size::ZERO };
        let room = node.content_rect().size();
        let needed = self.measure.measure(content, room.width);
        Size::new((needed.width - room.width).max(0.0), (needed.height - room.height).max(0.0))
    }

    /// What's over the middle of it, unless that floats, as a menu does.
    fn over(&self, index: usize) -> Option<usize> {
        let nodes = &self.layout.nodes;
        let shown = nodes[index].visible_rect();
        if shown.is_empty() {
            return None;
        }
        let pressed = is_control(&nodes[index]);
        let hides = |node: &Node<M>| {
            let painted = node.paint.background.is_some_and(|color| color.alpha >= 1.0) || node.native.is_some();
            if pressed { node.claims_pointer() } else { painted }
        };
        let middle = nodes[index].pieces.first().map_or(shown, |piece| piece.intersect(&shown)).center();
        let over = self.hit(self.drawn_at(index, middle), hides)?;
        let related = self.layout.is_within(over, index) || self.layout.is_within(index, over);
        (!related && over > index && self.surface_of(over) == self.surface_of(index)).then_some(over)
    }

    /// It can't be scrolled clear of what's over it, and that isn't only something small put on it.
    fn stays_over(&self, over: usize, index: usize) -> bool {
        let nodes = &self.layout.nodes;
        let (above, below) = (&nodes[over].rect, &nodes[index].rect);
        self.scroller_of(over) == self.scroller_of(index) && (holds(above, below) || !holds(below, above))
    }

    /// What it floats in, if anything.
    fn surface_of(&self, index: usize) -> usize {
        self.chain_of(index).last().unwrap_or(index)
    }

    fn scroller_of(&self, index: usize) -> Option<usize> {
        let scrolls = |above: &usize| self.layout.nodes[*above].tracks().any(|track| track.max_offset() > SLACK.into());
        self.chain_of(index).skip(1).find(scrolls)
    }

    /// Where its words are, which may be less than the room it has.
    fn inked(&self, index: usize) -> Rect {
        let node = &self.layout.nodes[index];
        let rect = node.content_rect();
        match &node.content {
            Content::Text(content) if content.align == TextAlign::Start => {
                let needed = self.measure.measure(content, rect.width);
                Rect { width: rect.width.min(needed.width), ..rect }
            }
            Content::Text(_) => rect,
            _ => node.rect,
        }
    }

    fn overlapping(&self, subjects: &[usize], told: &BTreeSet<usize>) -> Vec<(usize, usize)> {
        let nodes = &self.layout.nodes;
        let plain = |index: &usize| {
            nodes[*index].pieces.is_empty() && !self.chain_of(*index).any(|above| told.contains(&above))
        };
        let mut placed: Vec<(usize, Rect)> =
            subjects.iter().copied().filter(plain).map(|index| (index, self.inked(index))).collect();
        placed.sort_by(|(_, one), (_, other)| one.y.total_cmp(&other.y));
        let mut pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (place, (one, rect)) in placed.iter().enumerate() {
            for (other, below) in placed[place + 1..].iter().take_while(|(_, below)| below.y < rect.bottom() - SLACK) {
                if rect.x.max(below.x) + SLACK < rect.right().min(below.right())
                    && self.really_overlap((*one, rect), (*other, below))
                {
                    pairs.insert((*one.min(other), *one.max(other)));
                }
            }
        }
        let inner = |(one, other): &(usize, usize)| {
            let above = self.chain_of(*one).flat_map(|one| self.chain_of(*other).map(move |other| (one, other)));
            above.skip(1).any(|(one, other)| pairs.contains(&(one.min(other), one.max(other))))
        };
        pairs.iter().filter(|pair| !inner(pair)).copied().collect()
    }

    fn really_overlap(&self, (one, rect): (usize, &Rect), (other, below): (usize, &Rect)) -> bool {
        let nodes = &self.layout.nodes;
        let related = self.layout.is_within(one, other) || self.layout.is_within(other, one);
        let apart = self.surface_of(one) != self.surface_of(other) || self.scroller_of(one) != self.scroller_of(other);
        if related || apart {
            return false;
        }
        let words = has_words(&nodes[one]) && has_words(&nodes[other]);
        // One wholly on another is put there, such as a button on a card.
        words || !(holds(rect, below) || holds(below, rect))
    }
}
