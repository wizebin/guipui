//! What nodes are looked for by, so that nothing goes through all of them to find a few.

use std::iter::successors;
use std::sync::Arc;

use crate::element::Shading;
use crate::element::handlers::Handlers;
use crate::geometry::Rect;
use crate::id::NodeId;
use crate::paint::display::{may_show, reach_of};
use crate::paint::image::ImageSource;
use crate::paint::{Color, Paint};
use crate::ui::layout::{Content, Layout, Node, Props, ScrollInfo};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Mark {
    /// Some of its own box isn't cut away.
    Seen,
    Scrolls,
    Moves,
    Shades,
    Eases,
    /// How long it has been there matters.
    Timed,
    Keys,
    KeyChange,
    Commands,
    Dismisses,
    Files,
    Placed,
    Scrolled,
    Scope,
    Autofocus,
    Focusable,
    Native,
    Blurs,
    Panel,
    /// It shows what something else draws.
    Picture,
}

const LISTS: usize = Mark::Picture as usize + 1;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Marks(u32);

impl Marks {
    fn each(marks: impl IntoIterator<Item = (Mark, bool)>) -> Marks {
        marks.into_iter().fold(Marks::default(), |marks, (mark, has)| marks.with(mark, has))
    }

    fn of(props: &Props) -> Marks {
        let motion = props.motion.is_some() || props.part_motion.is_some();
        let shades_by = matches!(props.effect, Some(Shading::By(_)));
        Marks::each([
            (Mark::Moves, motion || props.transform.is_some() || props.panel.is_some()),
            (Mark::Shades, props.effect.is_some()),
            (Mark::Eases, props.transition.is_some()),
            (Mark::Timed, motion || shades_by),
            (Mark::Scope, props.focus_scope),
            (Mark::Autofocus, props.autofocus),
            (Mark::Focusable, props.focusable),
            (Mark::Native, props.native.is_some()),
            (Mark::Blurs, props.paint.desktop_blur.is_some()),
            (Mark::Panel, props.panel.is_some()),
            (Mark::Picture, matches!(props.content, Content::Image(ImageSource::Picture { .. }))),
        ])
    }

    fn heard<M>(handlers: &Handlers<M>) -> Marks {
        Marks::each([
            (Mark::Timed, handlers.appear.is_some()),
            (Mark::Keys, handlers.keys.is_some()),
            (Mark::KeyChange, handlers.key_change.is_some()),
            (Mark::Commands, !handlers.commands.is_empty() || !handlers.shortcuts.is_empty()),
            (Mark::Dismisses, handlers.dismiss.is_some()),
            (Mark::Files, handlers.drop.is_some() || handlers.files_over.is_some()),
            (Mark::Placed, handlers.placed.is_some()),
            (Mark::Scrolled, handlers.scrolled.is_some()),
        ])
    }

    fn with(self, mark: Mark, has: bool) -> Marks {
        Marks(self.0 | u32::from(has) << mark as u32)
    }

    fn has(self, mark: Mark) -> bool {
        self.0 & 1 << mark as u32 != 0
    }

    fn lists(self) -> impl Iterator<Item = usize> {
        let some = |left: u32| (left != 0).then_some(left);
        successors(some(self.0), move |left| some(left & (left - 1))).map(|left| left.trailing_zeros() as usize)
    }
}

/// What placing a node asks of its `Props`, which are too far away in memory to read for every one of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gist {
    marks: Marks,
    heard: Marks,
    /// How far any outline of it reaches, in any state.
    pub outlined: f32,
    pub color: Option<Color>,
    pub strokes: bool,
    pub clips: bool,
    /// It says it's disabled itself.
    pub disables: bool,
    /// It has a `Place` to be told of.
    pub placed_in: bool,
}

impl Gist {
    pub(crate) fn of(props: &Props) -> Gist {
        let reach = |paint: &Paint| paint.outline.map_or(0.0, |outline| (outline.gap + outline.width).max(0.0));
        let states = props
            .states
            .iter()
            .flat_map(|states| [states.focused, states.hovered, states.pressed, states.disabled].into_iter().flatten());
        let outlined = states.map(|look| reach(&look.over(&props.paint))).fold(reach(&props.paint), f32::max);
        Gist {
            marks: Marks::of(props),
            heard: Marks::default(),
            outlined,
            color: props.paint.color,
            strokes: matches!(props.content, Content::Strokes(_)),
            clips: props.clips,
            disables: props.semantics.as_ref().is_some_and(|semantics| semantics.disabled),
            placed_in: props.place.is_some(),
        }
    }

    pub(crate) fn hearing<M>(self, handlers: Option<&Handlers<M>>) -> Gist {
        Gist { heard: handlers.map(Marks::heard).unwrap_or_default(), ..self }
    }

    fn all(&self) -> Marks {
        Marks(self.marks.0 | self.heard.0)
    }

    pub(crate) fn has(&self, mark: Mark) -> bool {
        self.all().has(mark)
    }
}

/// Where a node is, and all else of it that can be otherwise though its `Props` are the same.
pub(crate) struct Spot {
    pub id: NodeId,
    pub parent: Option<usize>,
    pub rect: Rect,
    pub clip: Rect,
    pub within: Rect,
    pub scroll: Option<ScrollInfo>,
    pub across: Option<ScrollInfo>,
    pub pinned: (bool, bool),
    pub disabled: bool,
    pub dims: bool,
    pub extent: Option<(usize, usize)>,
    pub cell: Option<(usize, usize)>,
    pub place_among: (usize, usize),
    pub ink: Color,
}

impl<M> Node<M> {
    fn new(spot: Spot, props: &Arc<Props>, handlers: Option<&Arc<Handlers<M>>>, gist: Gist) -> Node<M> {
        let Spot { id, parent, rect, clip, within, scroll, across, pinned, .. } = spot;
        let Spot { disabled, dims, extent, cell, place_among, ink, .. } = spot;
        let (pinned_x, pinned_y) = pinned;
        let (props, handlers) = (props.clone(), handlers.cloned());
        let (pieces, called, floating) = (Vec::new(), Vec::new(), false);
        Node {
            id,
            parent,
            rect,
            clip,
            within,
            scroll,
            across,
            pinned_x,
            pinned_y,
            floating,
            afloat_on: None,
            disabled,
            dims,
            extent,
            cell,
            place_among,
            pieces,
            props,
            handlers,
            gist,
            ink,
            called,
        }
    }

    fn go_to(&mut self, spot: Spot) {
        let Spot { id, parent, rect, clip, within, scroll, across, pinned, .. } = spot;
        let Spot { disabled, dims, extent, cell, place_among, ink, .. } = spot;
        (self.id, self.parent, self.rect, self.clip, self.within) = (id, parent, rect, clip, within);
        (self.scroll, self.across, (self.pinned_x, self.pinned_y)) = (scroll, across, pinned);
        (self.disabled, self.dims, self.floating, self.afloat_on) = (disabled, dims, false, None);
        (self.extent, self.cell, self.place_among, self.ink) = (extent, cell, place_among, ink);
    }
}

const NOTHING: u32 = u32::MAX;

/// A node and what's in it, but not what floats from there, which comes after everything.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    outer: u32,
    end: u32,
    within: Rect,
    reach: Option<Rect>,
    hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Found {
    lists: [Vec<u32>; LISTS],
    parts: Vec<Part>,
    ids: Vec<NodeId>,
    /// Each panel, and the first node that comes after where it's written.
    pub(crate) written: Vec<(usize, usize)>,
    /// Some of `ids` aren't what `index` was made from.
    moved: bool,
}

impl<M> Layout<M> {
    pub(crate) fn of(nodes: Vec<Node<M>>) -> Layout<M> {
        let mut layout = Layout::default();
        layout.nodes.reserve(nodes.len());
        nodes.into_iter().for_each(|node| layout.push(node));
        layout.finish();
        layout
    }

    /// Those there stay until they're put again or it's finished, as most turn out the same.
    pub(crate) fn begin(&mut self) {
        self.found.written.clear();
        self.found.parts.clear();
        self.found.lists.iter_mut().for_each(Vec::clear);
    }

    /// How many have been put.
    pub(crate) fn count(&self) -> usize {
        self.found.parts.len()
    }

    fn push(&mut self, node: Node<M>) {
        self.nodes.push(node);
        self.note();
    }

    /// Each comes after what it's in.
    pub(crate) fn put(
        &mut self,
        spot: Spot,
        props: &Arc<Props>,
        handlers: Option<&Arc<Handlers<M>>>,
        gist: Gist,
    ) -> &mut Node<M> {
        let at = self.count();
        match self.nodes.get_mut(at) {
            Some(node) if Arc::ptr_eq(&node.props, props) => {
                node.go_to(spot);
                if node.handlers.as_ref().map(Arc::as_ptr) != handlers.map(Arc::as_ptr) {
                    (node.handlers, node.gist) = (handlers.cloned(), gist);
                }
            }
            Some(node) => *node = Node::new(spot, props, handlers, gist),
            None => self.nodes.push(Node::new(spot, props, handlers, gist)),
        }
        self.note();
        &mut self.nodes[at]
    }

    fn note(&mut self) {
        let at = self.count();
        let node = &self.nodes[at];
        match self.found.ids.get_mut(at) {
            Some(id) if *id == node.id => {}
            Some(id) => (*id, self.found.moved) = (node.id, true),
            None => {
                self.found.ids.push(node.id);
                self.found.moved = true;
            }
        }
        let outer = node.drawn_in().map_or(NOTHING, |parent| parent as u32);
        let seen = !node.rect.intersect(&node.own_clip()).is_empty();
        let scrolls = node.scroll.is_some() || node.across.is_some();
        for list in node.gist.all().with(Mark::Seen, seen).with(Mark::Scrolls, scrolls).lists() {
            self.found.lists[list].push(at as u32);
        }
        let part = Part { outer, end: at as u32 + 1, within: node.within, reach: reach_of(node), hidden: false };
        self.found.parts.push(part);
    }

    /// Has it drawn over all of a panel, or of the window.
    pub(crate) fn float(&mut self, at: usize, on: Option<usize>) {
        (self.nodes[at].floating, self.nodes[at].afloat_on) = (true, on);
        self.found.parts[at].outer = on.map_or(NOTHING, |on| on as u32);
    }

    pub(crate) fn finish(&mut self) {
        self.nodes.truncate(self.found.parts.len());
        let Found { parts, ids, moved, .. } = &mut self.found;
        for at in (0..parts.len()).rev() {
            let part = &mut parts[at];
            part.hidden = part.reach.is_none_or(|reach| !may_show(&reach, &part.within));
            let Part { outer, end, reach, .. } = *part;
            if outer != NOTHING {
                let around = &mut parts[outer as usize];
                around.end = around.end.max(end);
                around.reach = match (around.reach, reach) {
                    (Some(one), Some(other)) => Some(one.around(&other)),
                    (one, other) => one.or(other),
                };
            }
        }
        if std::mem::take(moved) || ids.len() != self.nodes.len() {
            ids.truncate(self.nodes.len());
            self.index.clear();
            self.index.reserve(ids.len());
            self.index.extend(ids.iter().enumerate().map(|(place, id)| (*id, place)));
        }
    }

    /// In the order they're painted.
    pub(crate) fn marked(&self, mark: Mark) -> impl DoubleEndedIterator<Item = (usize, &Node<M>)> {
        self.found.lists[mark as usize].iter().map(|at| (*at as usize, &self.nodes[*at as usize]))
    }

    pub(crate) fn has(&self, mark: Mark) -> bool {
        !self.found.lists[mark as usize].is_empty()
    }

    /// Where the next one is that isn't in this, if nothing that's in this can show.
    pub(crate) fn past_hidden(&self, index: usize) -> Option<usize> {
        let part = &self.found.parts[index];
        part.hidden.then_some(part.end as usize)
    }
}
