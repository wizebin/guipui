//! Everything on screen in the order it's painted, with where it is.

pub(crate) mod marks;

use std::ops::{Deref, Range};
use std::sync::{Arc, Mutex, PoisonError};

use std::any::TypeId;

use crate::component::{Cx, Provided, Render, Screen, States};
use crate::element::handlers::Handlers;
use crate::element::{Element, InputContent, Motion, Mounted, PartMotion, Shading, TextContent, TextEntry};
use crate::geometry::{Axis, Insets, Point, Rect, Size};
use crate::group::Group;
use crate::id::{IdMap, NodeId, made_by};
use crate::native::Native;
use crate::paint::canvas::Canvas;
use crate::paint::image::ImageSource;
use crate::paint::picture::Picture;
use crate::paint::stroke::Strokes;
use crate::paint::{Color, Paint, StatePaint, Transform};
use crate::platform::Cursor;
use crate::platform::Preferences;
use crate::ui::layout::marks::{Found, Gist, Mark};

/// Something that scrolls one way, and how far it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollInfo {
    pub axis: Axis,
    /// Where what's scrolled shows, in the window.
    pub viewport: Rect,
    /// That and the padding around it.
    pub edge: Rect,
    /// How long all of it is, and never less than the viewport.
    pub content: f64,
    /// How far it's scrolled from its start.
    pub offset: f64,
}

impl ScrollInfo {
    /// Clips only along the scrolling axis, so content that grows sideways, like a focused button, isn't cut.
    pub fn clip(&self) -> Rect {
        let reach = 1.0e6;
        let edge = self.edge;
        match self.axis {
            Axis::Vertical => Rect::new(-reach, edge.y, reach * 2.0, edge.height),
            Axis::Horizontal => Rect::new(edge.x, -reach, edge.width, reach * 2.0),
        }
    }

    pub fn max_offset(&self) -> f64 {
        (self.content - f64::from(self.axis.main(self.viewport.size()))).max(0.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    None,
    Text(TextContent),
    Input(InputContent),
    Image(ImageSource),
    Strokes(Strokes),
}

/// Where an element was last laid out, for whatever happens later to read. Keep one with `cx.memo` and give it to an
/// element with `.place_in`. Motion and transforms aren't in it.
#[derive(Clone, Debug, Default)]
pub struct Place(Arc<Mutex<(Rect, Size)>>);

impl Place {
    pub fn get(&self) -> Rect {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).0
    }

    /// Before it's rounded to whole pixels, which can differ as it moves.
    pub(crate) fn size(&self) -> Size {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).1
    }

    pub(crate) fn set(&self, rect: Rect, size: Size) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = (rect, size);
    }
}

impl PartialEq for Place {
    fn eq(&self, other: &Place) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
pub struct Props {
    pub key: Option<String>,
    pub content: Content,
    pub paint: Paint,
    pub states: Option<Box<StatePaint>>,
    pub focusable: bool,
    pub blocks_pointer: bool,
    pub keeps_drags: bool,
    pub motion: Option<Motion>,
    pub part_motion: Option<PartMotion>,
    pub transform: Option<Transform>,
    pub group: Option<Group>,
    pub clips: bool,
    pub cursor: Option<Cursor>,
    pub semantics: Option<Box<crate::access::Semantics>>,
    pub hint: Option<Arc<str>>,
    pub selectable: bool,
    pub bare: bool,
    pub sticks: bool,
    pub culls: bool,
    pub selection_group: bool,
    pub selection_column: Option<usize>,
    pub transition: Option<f32>,
    pub focus_scope: bool,
    pub autofocus: bool,
    pub place: Option<Place>,
    pub effect: Option<Shading>,
    pub entry: Option<Box<TextEntry>>,
    pub native: Option<Arc<Native>>,
    pub(crate) panel: Option<Mounted>,
    pub inset: Insets,
}

pub(crate) const EVERYWHERE: Rect = Rect::new(-1.0e6, -1.0e6, 2.0e6, 2.0e6);

pub struct Node<M> {
    pub id: NodeId,
    pub parent: Option<usize>,
    pub rect: Rect,
    /// As though nothing had been moved by a transform.
    pub clip: Rect,
    /// What cuts it since the innermost thing around it that a transform moves, in the space of that.
    pub(crate) within: Rect,
    pub scroll: Option<ScrollInfo>,
    pub across: Option<ScrollInfo>,
    pub pinned_x: bool,
    pub pinned_y: bool,
    pub floating: bool,
    /// The `panel` it floats in, if it's in one.
    pub(crate) afloat_on: Option<usize>,
    pub disabled: bool,
    /// It's what was disabled, rather than something in that.
    pub dims: bool,
    pub extent: Option<(usize, usize)>,
    pub cell: Option<(usize, usize)>,
    /// Which it is of what it's in, or its cell.
    pub(crate) place_among: (usize, usize),
    /// The parts of `rect` it's in, one for each line, for something over text. Empty when it's all of it.
    pub pieces: Vec<Rect>,
    pub(crate) props: Arc<Props>,
    pub handlers: Option<Arc<Handlers<M>>>,
    pub(crate) gist: Gist,
    /// What its words are drawn in: its own colour, or that of the nearest thing around it that has one.
    pub ink: Color,
    /// The keys of the components it was rendered by.
    pub(crate) called: Vec<Arc<str>>,
}

impl<M> Deref for Node<M> {
    type Target = Props;

    fn deref(&self) -> &Props {
        &self.props
    }
}

impl<M> Node<M> {
    /// What it moves, fades and is cut with. What floats is only with the window, or the panel it's on.
    pub(crate) fn drawn_in(&self) -> Option<usize> {
        if self.floating { self.afloat_on } else { self.parent }
    }

    /// What cuts where it's put in what it's drawn in. A panel is shown somewhere else altogether.
    pub(crate) fn cut_around(&self) -> Rect {
        if self.gist.has(Mark::Panel) { EVERYWHERE } else { self.within }
    }

    /// Something else's drawing that it shows, in which a panel may be.
    pub(crate) fn picture(&self) -> Option<&Picture> {
        match &self.content {
            Content::Image(ImageSource::Picture { picture, .. }) => Some(picture),
            _ => None,
        }
    }

    pub fn child_clip(&self) -> Option<Rect> {
        match (self.scroll, self.across) {
            (Some(info), Some(across)) => Some(info.clip().intersect(&across.clip())),
            (Some(info), None) => Some(info.clip()),
            _ => self.gist.clips.then_some(self.rect),
        }
    }

    pub(crate) fn has_text_menu(&self) -> bool {
        !self.disabled && (self.selectable || matches!(self.content, Content::Input(_)))
    }

    pub fn tracks(&self) -> impl Iterator<Item = ScrollInfo> {
        self.scroll.into_iter().chain(self.across)
    }

    pub fn track(&self, axis: Axis) -> Option<ScrollInfo> {
        self.tracks().find(|info| info.axis == axis)
    }

    pub fn text(&self) -> Option<&str> {
        match &self.content {
            Content::Text(content) => Some(&content.text),
            Content::Input(content) => Some(&content.text.text),
            Content::None => self.entry.as_ref().map(|entry| &*entry.text),
            _ => None,
        }
    }

    pub fn content_rect(&self) -> Rect {
        self.rect.inset(self.inset)
    }

    pub fn visible_rect(&self) -> Rect {
        self.rect.intersect(&self.clip)
    }

    pub fn is_visible(&self) -> bool {
        !self.visible_rect().is_empty()
    }

    pub(crate) fn moves(&self) -> bool {
        self.gist.has(Mark::Moves)
    }

    pub(crate) fn own_clip(&self) -> Rect {
        if self.moves() && !self.gist.has(Mark::Panel) { EVERYWHERE } else { self.within }
    }

    pub fn contains(&self, point: Point) -> bool {
        self.covers(point) && self.clip.contains(point)
    }

    pub(crate) fn covers(&self, point: Point) -> bool {
        let in_pieces = || self.pieces.is_empty() || self.pieces.iter().any(|piece| piece.contains(point));
        self.rect.contains(point) && in_pieces()
    }

    pub fn takes_focus(&self) -> bool {
        self.focusable && !self.disabled
    }

    pub fn claims_pointer(&self) -> bool {
        let hears =
            self.handlers.as_ref().is_some_and(|handlers| handlers.scroll.is_some() || handlers.hover.is_some());
        self.acts_on_press() || hears || self.blocks_pointer || self.selection_group || self.scroll.is_some()
    }

    /// Whether the host draws it, as with a scene.
    pub fn is_scene(&self) -> bool {
        matches!(&self.props.content, Content::Image(ImageSource::Picture { picture, .. }) if Canvas::of(picture).is_none())
    }

    /// Whether a press on it, or on anything in it, does something.
    pub fn acts_on_press(&self) -> bool {
        let handles = self.handlers.as_ref().is_some_and(|handlers| {
            handlers.press.is_some()
                || handlers.pointer.is_some()
                || handlers.double.is_some()
                || handlers.carry.is_some()
                || handlers.item.is_some()
                || handlers.pinch.is_some()
                || !handlers.buttons.is_empty()
                || handlers.track.is_some()
                || handlers.cells.is_some()
                || !handlers.swipes.is_empty()
        });
        handles || self.focusable || self.selectable
    }

    /// Whether there's anything of it to point at. What's clear and does nothing is looked through.
    pub(crate) fn is_there(&self) -> bool {
        let seen = self.paint.background.is_some_and(|color| color.alpha > 0.0) || self.paint.gradient.is_some();
        seen || self.claims_pointer() || self.native.is_some() || !matches!(self.content, Content::None)
    }

    /// Whether it's only in the way of a pointer so that a wheel or a finger can scroll it.
    pub(crate) fn only_scrolls(&self) -> bool {
        let quiet = self.handlers.is_none() && !self.focusable && !self.blocks_pointer;
        quiet && !self.selectable && !self.selection_group && self.scroll.is_some()
    }

    /// Whether pressing it does something of its own.
    pub(crate) fn takes_press(&self) -> bool {
        let heard = self.handlers.as_ref().is_some_and(|handlers| {
            handlers.press.is_some()
                || handlers.pointer.is_some()
                || handlers.double.is_some()
                || handlers.carry.is_some()
                || handlers.item.is_some()
                || handlers.pinch.is_some()
                || !handlers.swipes.is_empty()
        });
        heard || self.focusable || matches!(self.content, Content::Input(_))
    }
}

impl<M> Clone for Node<M> {
    fn clone(&self) -> Node<M> {
        Node {
            pieces: self.pieces.clone(),
            props: self.props.clone(),
            handlers: self.handlers.clone(),
            called: self.called.clone(),
            ..*self
        }
    }
}

pub struct Layout<M> {
    pub nodes: Vec<Node<M>>,
    pub index: IdMap<usize>,
    pub(crate) found: Found,
}

impl<M> Default for Layout<M> {
    fn default() -> Layout<M> {
        Layout { nodes: Vec::new(), index: IdMap::default(), found: Found::default() }
    }
}

impl<M> Layout<M> {
    /// This and what's in it, with nothing around them to cut them.
    pub(crate) fn part(&self, index: usize) -> Layout<M> {
        let outer = self.nodes[index].within;
        let mut kept = vec![index];
        let mut nodes = vec![Node {
            parent: None,
            floating: false,
            afloat_on: None,
            within: EVERYWHERE,
            ..self.nodes[index].clone()
        }];
        for (at, node) in self.nodes.iter().enumerate().skip(index + 1) {
            let Some(parent) = node.parent.and_then(|parent| kept.binary_search(&parent).ok()) else { break };
            let within = if node.within == outer { EVERYWHERE } else { node.within };
            let afloat_on = node.afloat_on.and_then(|on| kept.binary_search(&on).ok());
            nodes.push(Node { parent: Some(parent), within, afloat_on, ..node.clone() });
            kept.push(at);
        }
        Layout::of(nodes)
    }

    pub fn get(&self, id: NodeId) -> Option<&Node<M>> {
        self.index.get(&id).map(|index| &self.nodes[*index])
    }

    pub fn find(&self, key: &str) -> Option<&Node<M>> {
        let own = self.nodes.iter().find(|node| node.key.as_deref() == Some(key));
        own.or_else(|| self.nodes.iter().find(|node| node.called.iter().any(|called| **called == *key)))
    }

    /// The first node that comes after where a panel is written.
    pub(crate) fn written_before(&self, panel: usize) -> usize {
        self.found.written.iter().find(|(index, _)| *index == panel).map_or(panel, |(_, next)| *next)
    }

    /// The panel it's on, or None if that's the window.
    pub(crate) fn panel_of(&self, index: usize) -> Option<usize> {
        self.marked(Mark::Panel).map(|(panel, _)| panel).rfind(|panel| *panel <= index)
    }

    /// Everything on a panel, or in the window, which come one after another.
    pub(crate) fn all_on(&self, panel: Option<usize>) -> Range<usize> {
        let first = panel.unwrap_or(0);
        let next = self.marked(Mark::Panel).map(|(next, _)| next).find(|next| panel.is_none_or(|panel| *next > panel));
        first..next.unwrap_or(self.nodes.len())
    }

    pub fn is_within(&self, index: usize, ancestor: usize) -> bool {
        let mut current = Some(index);
        while let Some(at) = current {
            if at == ancestor {
                return true;
            }
            current = self.nodes[at].parent;
        }
        false
    }
}

type Rendered<M> = (Arc<dyn Render<M>>, Arc<Element<M>>, Vec<TypeId>);

pub struct Components<M> {
    cache: IdMap<Rendered<M>>,
    pub states: States,
}

impl<M> Default for Components<M> {
    fn default() -> Components<M> {
        Components { cache: IdMap::default(), states: States::default() }
    }
}

impl<M> Components<M> {
    pub(crate) fn resolve(
        &mut self,
        render: &Arc<dyn Render<M>>,
        id: NodeId,
        contexts: &[Provided],
    ) -> (Arc<Element<M>>, Option<&'static str>) {
        let mut why = "new";
        if let Some((previous, output, _)) = self.cache.get(&id) {
            if previous.kind() != render.kind() {
                self.states.forget(id);
            } else if !self.states.is_dirty(id) && previous.same(&**render) {
                return (output.clone(), None);
            } else {
                why = if self.states.is_dirty(id) { "state" } else { "props" };
            }
        }
        self.states.renders(id);
        let mut cx = Cx::new(id, &mut self.states, contexts);
        let output = Arc::new(made_by(id, || render.render(&mut cx)));
        let used = cx.into_used();
        self.states.clean(id);
        self.cache.insert(id, (render.clone(), output.clone(), used));
        (output, Some(why))
    }

    pub(crate) fn rendered(&self, id: NodeId) -> Option<Arc<dyn Render<M>>> {
        self.cache.get(&id).map(|(render, ..)| render.clone())
    }

    pub(crate) fn context_changed(&mut self, kind: TypeId) {
        for (id, (.., used)) in &self.cache {
            if used.contains(&kind) {
                self.states.touch(*id);
            }
        }
    }

    pub(crate) fn moved(&mut self, id: NodeId) {
        let everywhere = [TypeId::of::<Screen>(), TypeId::of::<Preferences>()];
        if self.cache.get(&id).is_some_and(|(.., used)| used.iter().any(|kind| !everywhere.contains(kind))) {
            self.states.touch(id);
        }
    }

    pub(crate) fn forget(&mut self, id: NodeId) {
        self.cache.remove(&id);
        self.states.forget(id);
    }
}
