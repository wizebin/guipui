#[cfg(any(debug_assertions, feature = "testing"))]
mod anew;
mod compare;
pub(crate) mod gather;
mod measure;
mod place;
mod scopes;
mod sizing;
mod snapshot;
mod uneven;

use crate::native::Natives;
use crate::platform::Preferences;
use crate::ui::tree::compare::{
    border_of, builds_children, holds_children, props_of, same_props, same_rows, same_shape,
};
use std::sync::Arc;

use crate::access::Semantics;
use crate::component::{Action, Provided, Screen};
use crate::element::handlers::Handlers;
use crate::element::{Element, Kind, Rows};
use crate::geometry::{Axis, Point, Rect, Size};
use crate::id::{IdMap, NodeId};
use crate::profile::{self, Phase, component_name};
use crate::style::{Align, Justify, Style};
use crate::text::TextMeasure;
use crate::ui::layout::marks::{Gist, Mark};
use crate::ui::layout::{Components, Content, Layout, Props};
use crate::ui::tree::scopes::Scopes;
use crate::ui::tree::sizing::{pitch, tiles_across};
use crate::ui::tree::uneven::Uneven;

/// The menu of text, over everything.
pub(super) const OVER: &str = "guipui-over";

const OVERSCAN: usize = 1;
const MEASURE_MEMORY: usize = 6;
/// Keeps the ids of links apart from those of the elements in the same text.
const FIRST_LINK: usize = 1 << 24;

/// How far each region is scrolled. None is for one that hasn't been, or that's at its end and stays there.
pub(crate) type Offsets<'a> = &'a dyn Fn(NodeId, Axis) -> Option<f64>;

#[derive(Clone, Copy)]
pub(crate) struct Pass<'a> {
    pub screen: Size,
    pub measure: &'a dyn TextMeasure,
    pub offsets: Offsets<'a>,
    pub keep: Option<NodeId>,
    pub snap: Option<f32>,
}

impl Pass<'_> {
    fn whole(&self, along: f32) -> f32 {
        self.snap.map_or(along, |scale| (along * scale).round() / scale)
    }

    /// Centres on whole pixels. Between them, each thing inside would round its own way, and wobble as it all moved.
    fn aligned(&self, align: Align, space: f32, size: f32) -> f32 {
        match align {
            Align::Start | Align::Stretch => 0.0,
            Align::Center => self.whole((space - size) * 0.5),
            Align::End => space - size,
        }
    }

    fn justified(&self, justify: Justify, free: f32, gap: f32, count: usize) -> (f32, f32) {
        match justify {
            Justify::Start => (0.0, gap),
            Justify::Center => (self.whole(free * 0.5), gap),
            Justify::End => (free, gap),
            Justify::SpaceBetween if count > 1 => (0.0, gap + free / (count - 1) as f32),
            Justify::SpaceBetween => (0.0, gap),
        }
    }
}

#[derive(Clone, Copy)]
struct Geometry {
    axis: Axis,
    viewport: Rect,
    edge: Rect,
    content: f64,
    /// How far along the content its children's places are measured from. An `f32` can't tell pixels apart after millions
    /// of them.
    base: f64,
}

/// Lists shorter than this are measured from their start.
const BASES: f64 = 65536.0;

fn base_near(offset: f64) -> f64 {
    (offset / BASES).floor() * BASES
}

#[derive(Clone)]
struct Instance<M> {
    owner: NodeId,
    key: Option<Arc<str>>,
    said: Option<Box<Semantics>>,
    asked: Option<Arc<Element<M>>>,
}

impl<M> PartialEq for Instance<M> {
    /// Handlers can't be compared, so one that was asked for anything is never the same.
    fn eq(&self, other: &Instance<M>) -> bool {
        let bare = self.asked.is_none() && other.asked.is_none();
        bare && self.owner == other.owner && self.key == other.key && self.said == other.said
    }
}

struct Retained<M> {
    id: NodeId,
    scope: Scopes,
    parent: Option<usize>,
    children: Vec<usize>,
    kind: Kind<M>,
    style: Style,
    border: f32,
    props: Arc<Props>,
    /// Always those of the last element, as closures can't be compared.
    handlers: Option<Arc<Handlers<M>>>,
    gist: Gist,
    provides: Vec<Provided>,
    instances: Vec<Instance<M>>,
    measured: Vec<(Size, Size)>,
    offset: Point,
    size: Size,
    placed: bool,
    dirty: bool,
    scroll: Option<Geometry>,
    across: Option<Geometry>,
    pinned: (bool, bool),
    rows: (usize, usize),
    cells: Vec<(usize, usize)>,
    /// The last of `cells` is out of view, and only there for the focus.
    kept_for_focus: bool,
    uneven: Option<Box<Uneven>>,
    /// How long a list was taken to be as its size was worked out from that.
    assumed_length: Option<f64>,
    /// A list is as wide as its first row, where it isn't told how wide to be.
    by_first: bool,
    pieces: Vec<Rect>,
    rows_stale: bool,
    seen: u64,
}

impl<M> Retained<M> {
    /// It's put over everything or on a panel, and not among what it's in.
    fn is_apart(&self) -> bool {
        self.style.float.is_some() || self.gist.has(Mark::Panel)
    }

    /// The end is however far that turns out to be.
    fn offset_on(&self, axis: Axis, offsets: Offsets) -> f64 {
        offsets(self.id, axis).unwrap_or(if self.props.sticks { f64::INFINITY } else { 0.0 })
    }
}

/// What a list or grid knows of what has happened to it, for one that's made again.
struct Recalled {
    /// The row or cell that it has only for the focus.
    apart: Option<(usize, usize)>,
    uneven: Option<Box<Uneven>>,
}

/// What was going on around a list as its rows are made.
struct Outside {
    boundary: Option<usize>,
    context: Vec<Provided>,
    epoch: u64,
    orphans: Vec<usize>,
}

pub(crate) struct Tree<M> {
    slots: Vec<Option<Retained<M>>>,
    free: Vec<usize>,
    emptied: Vec<usize>,
    index: IdMap<usize>,
    owners: IdMap<usize>,
    root: Option<usize>,
    over: Option<usize>,
    pub components: Components<M>,
    /// The pass going on. Rows are made in passes of their own while whatever is around them has one.
    epoch: u64,
    epochs: u64,
    orphans: Vec<usize>,
    boundary: Option<usize>,
    context: Vec<Provided>,
    screen: Option<Provided>,
    preferences: Option<Provided>,
    moved: Vec<(NodeId, Axis, f64)>,
    recalled: IdMap<Recalled>,
    /// Lists and grids to lay out again, as something they went by turned out to be otherwise.
    to_lay_out_again: Vec<NodeId>,
    /// The element of the one component that's being rendered again.
    redone: Option<usize>,
    /// Whether the host has the views of `native`, which are then shown and not what stands in for them.
    pub(crate) natives: Natives,
}

pub(super) const CARET_ROOM: f32 = 2.0;

impl<M> Default for Tree<M> {
    fn default() -> Tree<M> {
        Tree {
            slots: Vec::new(),
            free: Vec::new(),
            emptied: Vec::new(),
            index: IdMap::default(),
            owners: IdMap::default(),
            root: None,
            over: None,
            components: Components::default(),
            epoch: 0,
            epochs: 0,
            orphans: Vec::new(),
            boundary: None,
            context: Vec::new(),
            screen: None,
            preferences: None,
            moved: Vec::new(),
            recalled: IdMap::default(),
            to_lay_out_again: Vec::new(),
            redone: None,
            natives: Natives::None,
        }
    }
}

/// Keys mean something among the elements one component made, or that are in one list.
fn child_id<M>(parent: NodeId, scope: &Scopes, child: &Element<M>, index: usize) -> (NodeId, Scopes) {
    match child.key.as_deref() {
        Some(key) => {
            let id = scope.of(child.maker).keyed(key);
            (id, scope.keyed(child.maker, id))
        }
        None => (parent.indexed(index), scope.clone()),
    }
}

fn output_id<M>(output: &Element<M>, id: NodeId) -> NodeId {
    if matches!(output.kind, Kind::Component(_)) { id.indexed(0) } else { id }
}

#[derive(Clone, Copy)]
struct Floating {
    index: usize,
    parent: Option<usize>,
    against: Rect,
}

struct Taken<'a, M> {
    offsets: Offsets<'a>,
    snap: Option<f32>,
    layout: &'a mut Layout<M>,
    floats: Vec<Floating>,
    /// Each with how many nodes come before where it's written.
    panels: Vec<(Floating, usize)>,
}

struct WrapLine {
    /// Before any that `expand` have grown.
    fit: f32,
    main: f32,
    cross: f32,
    items: Vec<(usize, Size)>,
}

#[derive(Clone, Copy)]
struct Area {
    outer: Rect,
    inner: Rect,
}

struct Flowed {
    child: usize,
    style: Style,
    scrolls: bool,
}

impl<M: Clone + 'static> Tree<M> {
    fn recalled_apart(&self, id: NodeId) -> Option<(usize, usize)> {
        self.recalled.get(&id)?.apart
    }

    fn child_holding(&self, holder: usize, id: Option<NodeId>) -> Option<usize> {
        let mut at = *self.index.get(&id?)?;
        loop {
            let parent = self.at(at).parent?;
            if parent == holder {
                return Some(at);
            }
            at = parent;
        }
    }

    fn at(&self, index: usize) -> &Retained<M> {
        self.slots[index].as_ref().expect("the node is mounted")
    }

    fn at_mut(&mut self, index: usize) -> &mut Retained<M> {
        self.slots[index].as_mut().expect("the node is mounted")
    }

    fn reclaim(&mut self) {
        self.free.append(&mut self.emptied);
    }

    pub(crate) fn reconcile_root(&mut self, root: &Element<M>) {
        self.reclaim();
        self.epoch = self.new_epoch();
        let index = self.reconcile(None, root, NodeId::ROOT, &Scopes::root(NodeId::ROOT));
        if let Some(old) = self.root.filter(|old| *old != index) {
            self.orphans.push(old);
        }
        self.root = Some(index);
        self.flush_orphans();
    }

    pub(crate) fn reconcile_over(&mut self, over: Option<&Element<M>>) {
        self.reclaim();
        self.epoch = self.new_epoch();
        let id = NodeId::ROOT.keyed(OVER);
        let index = over.map(|over| self.reconcile(None, over, id, &Scopes::root(id)));
        if let Some(old) = self.over.filter(|old| Some(*old) != index) {
            self.orphans.push(old);
        }
        self.over = index;
        self.flush_orphans();
    }

    /// Has every component rendered again, for what they can't tell has changed.
    pub(crate) fn render_all(&mut self) {
        self.owners.keys().for_each(|owner| self.components.states.touch(*owner));
    }

    pub(crate) fn rerender(&mut self) {
        self.reclaim();
        loop {
            let mut waiting = Vec::new();
            for owner in self.components.states.dirty_owners() {
                match self.owners.get(&owner) {
                    Some(index) => waiting.push((self.depth(*index), owner)),
                    None => self.components.states.clean(owner),
                }
            }
            if waiting.is_empty() {
                return;
            }
            // Outermost first: rendering a component may render or remove the ones inside it.
            waiting.sort();
            for (_, owner) in waiting {
                if self.components.states.is_dirty(owner)
                    && let Some(index) = self.owners.get(&owner).copied()
                {
                    self.rerender_owner(index, owner);
                }
            }
        }
    }

    fn rerender_owner(&mut self, index: usize, owner: NodeId) {
        let Some(render) = self.components.rendered(owner) else {
            self.components.states.clean(owner);
            return;
        };
        let node = self.at(index);
        let depth = node.instances.iter().position(|instance| instance.owner == owner).unwrap_or(0);
        let instance = node.instances.get(depth).cloned();
        let (parent, scope) = (node.parent, node.scope.around(owner));
        let mut instances = node.instances[..depth].to_vec();
        self.epoch = self.new_epoch();
        let mut element = Element::from_kind(Kind::Component(render));
        if let Some(Instance { key, said, asked, .. }) = instance {
            if let Some(asked) = asked {
                element = element.within(&asked);
            }
            element.key = key.as_deref().map(str::to_owned);
            element.semantics = said;
        }
        let handed_down = self.context_at(index, false);
        let outside = std::mem::replace(&mut self.context, handed_down);
        self.redone = Some(index);
        let rendered = self.reconcile_chain(parent, &element, owner, &scope, &mut instances, false);
        self.context = outside;
        self.redone = None;
        if rendered != index {
            match parent {
                Some(parent) => {
                    for child in &mut self.at_mut(parent).children {
                        if *child == index {
                            *child = rendered;
                        }
                    }
                    self.mark(parent, true);
                }
                None if self.over == Some(index) => self.over = Some(rendered),
                None => self.root = Some(rendered),
            }
            self.orphans.push(index);
        }
        self.flush_orphans();
    }

    fn depth(&self, index: usize) -> usize {
        let mut depth = 0;
        let mut current = self.at(index).parent;
        while let Some(at) = current {
            depth += 1;
            current = self.at(at).parent;
        }
        depth
    }

    fn is_taken(&self, id: NodeId) -> bool {
        let holders = [self.index.get(&id), self.owners.get(&id)];
        holders.into_iter().flatten().any(|index| self.at(*index).seen == self.epoch || self.is_left_alone(*index))
    }

    /// While one component is rendered again, what's outside of it is still shown.
    fn is_left_alone(&self, index: usize) -> bool {
        let Some(redone) = self.redone else { return false };
        let mut outward = std::iter::successors(Some(index), |at| self.at(*at).parent);
        // What has moved already is under something seen this time.
        !outward.any(|at| at == redone || self.at(at).seen == self.epoch)
    }

    /// The rows already there are met before any new one, which could use a key that one of them does.
    fn keep_seen(&mut self, list: NodeId, rows: impl IntoIterator<Item = usize>) {
        let epoch = self.epoch;
        let mut waiting: Vec<usize> = rows.into_iter().collect();
        while let Some(at) = waiting.pop() {
            let node = self.at_mut(at);
            node.seen = epoch;
            if node.scope.id() == list {
                waiting.extend(&node.children);
            }
        }
    }

    fn reconcile(&mut self, parent: Option<usize>, element: &Element<M>, id: NodeId, scope: &Scopes) -> usize {
        let mut instances = Vec::new();
        if !self.is_taken(id) {
            return self.reconcile_chain(parent, element, id, scope, &mut instances, true);
        }
        log::warn!("two elements that are shown together share the key {:?}", element.key);
        let mut own = id;
        while self.is_taken(own) {
            own = own.keyed("guipui-again");
        }
        let scope = if scope.id() == id { scope.keyed(element.maker, own) } else { scope.clone() };
        self.reconcile_chain(parent, element, own, &scope, &mut instances, true)
    }

    fn reconcile_chain(
        &mut self,
        parent: Option<usize>,
        element: &Element<M>,
        id: NodeId,
        scope: &Scopes,
        instances: &mut Vec<Instance<M>>,
        unchanged: bool,
    ) -> usize {
        if let Kind::Component(render) = &element.kind {
            let mut timing = profile::time_named(Phase::Render, || component_name(render.props_name()));
            let outside = self.context.len();
            self.context.extend(element.provides.iter().cloned());
            let (output, why) = self.components.resolve(render, id, &self.context);
            self.context.truncate(outside);
            timing.rendered(why);
            let fresh = why.is_some();
            let said = element.semantics.clone();
            let asked = element.asked();
            let key = element.key.as_deref().map(Arc::from);
            instances.push(Instance { owner: id, key, said, asked: asked.clone() });
            let output_id = output_id(&output, id);
            if element.semantics.is_none() && asked.is_none() {
                return self.reconcile_chain(
                    parent,
                    &output,
                    output_id,
                    &scope.component(id),
                    instances,
                    unchanged && !fresh,
                );
            }
            let mut output = Element::clone(&output);
            if let Some(said) = &element.semantics {
                output.semantics = Some(Box::new(output.semantics.unwrap_or_default().under(said)));
            }
            if let Some(asked) = asked {
                output = output.within(&asked);
            }
            return self.reconcile_chain(
                parent,
                &output,
                output_id,
                &scope.component(id),
                instances,
                unchanged && !fresh,
            );
        }
        let epoch = self.epoch;
        let Some(index) = self.index.get(&id).copied() else {
            return self.mount(parent, element, id, scope, instances);
        };
        self.adopt(index, parent);
        let node = self.at_mut(index);
        (node.seen, node.scope) = (epoch, scope.clone());
        if unchanged && !instances.is_empty() && self.at(index).instances == *instances {
            return index;
        }
        self.set_instances(index, instances);
        self.update(index, element);
        index
    }

    fn mount(
        &mut self,
        parent: Option<usize>,
        element: &Element<M>,
        id: NodeId,
        scope: &Scopes,
        instances: &[Instance<M>],
    ) -> usize {
        let props = props_of(element);
        let node = Retained {
            id,
            scope: scope.clone(),
            parent,
            children: Vec::new(),
            kind: element.kind.clone(),
            style: element.style,
            border: border_of(element),
            gist: Gist::of(&props).hearing(element.handlers.as_deref()),
            props: Arc::new(props),
            handlers: element.handlers.clone(),
            provides: element.provides.clone(),
            instances: instances.to_vec(),
            measured: Vec::new(),
            offset: Point::ZERO,
            size: Size::ZERO,
            placed: false,
            dirty: true,
            scroll: None,
            across: None,
            pinned: (false, false),
            rows: (0, 0),
            cells: Vec::new(),
            kept_for_focus: false,
            uneven: self.recalled.get(&id).and_then(|recalled| recalled.uneven.clone()),
            assumed_length: None,
            by_first: false,
            pieces: Vec::new(),
            rows_stale: true,
            seen: self.epoch,
        };
        let index = match self.free.pop() {
            Some(index) => {
                self.slots[index] = Some(node);
                index
            }
            None => {
                self.slots.push(Some(node));
                self.slots.len() - 1
            }
        };
        self.index.insert(id, index);
        for instance in instances {
            self.owners.insert(instance.owner, index);
        }
        if holds_children(&element.kind) {
            let outside = self.context.len();
            self.context.extend(element.provides.iter().cloned());
            let children = self.reconcile_children(index, element, id, scope);
            self.context.truncate(outside);
            self.at_mut(index).children = children;
        }
        index
    }

    pub(crate) fn sized(size: Size) -> Tree<M> {
        let mut tree = Tree::default();
        tree.set_screen(Screen { size, ..Screen::default() });
        tree
    }

    pub(crate) fn set_screen(&mut self, screen: Screen) {
        let screen = Provided::new(screen);
        self.components.context_changed(screen.kind());
        self.screen = Some(screen);
        self.context = self.everywhere().cloned().collect();
    }

    pub(crate) fn set_preferences(&mut self, preferences: Preferences) {
        let preferences = Provided::new(preferences);
        self.components.context_changed(preferences.kind());
        self.preferences = Some(preferences);
        self.context = self.everywhere().cloned().collect();
    }

    fn everywhere(&self) -> impl Iterator<Item = &Provided> {
        self.screen.iter().chain(&self.preferences)
    }

    fn context_at(&self, index: usize, inside: bool) -> Vec<Provided> {
        let mut layers = Vec::new();
        let mut current = if inside { Some(index) } else { self.at(index).parent };
        while let Some(at) = current {
            let node = self.at(at);
            if !node.provides.is_empty() {
                layers.push(&node.provides);
            }
            current = node.parent;
        }
        self.everywhere().chain(layers.into_iter().rev().flatten()).cloned().collect()
    }

    fn provide(&mut self, index: usize, provides: &[Provided]) {
        let node = self.at(index);
        if node.provides.is_empty() && provides.is_empty() {
            return;
        }
        let differs = |from: &[Provided], provided: &Provided| !from.iter().any(|other| other.same_as(provided));
        let changed: Vec<_> = provides
            .iter()
            .filter(|provided| differs(&node.provides, provided))
            .chain(node.provides.iter().filter(|provided| differs(provides, provided)))
            .map(Provided::kind)
            .collect();
        self.at_mut(index).provides = provides.to_vec();
        for kind in changed {
            self.components.context_changed(kind);
        }
    }

    fn reconcile_children(&mut self, index: usize, element: &Element<M>, id: NodeId, scope: &Scopes) -> Vec<usize> {
        let mut children = Vec::with_capacity(element.children.len());
        if self.natives.have(&element.native) {
            return children;
        }
        for (position, child) in element.children.iter().enumerate() {
            // A hole only holds its place among its siblings' identities.
            if matches!(child.kind, Kind::Hole) {
                continue;
            }
            let (child_id, child_scope) = child_id(id, scope, child, position);
            children.push(self.reconcile(Some(index), child, child_id, &child_scope));
        }
        if let (Kind::Text(content), Some(handlers)) = (&element.kind, &element.handlers)
            && let (Some(spans), Some(follow)) = (&content.spans, &handlers.link)
        {
            for (place, (part, to)) in spans.links().into_iter().enumerate() {
                let words = content.text.get(part.clone()).unwrap_or_default();
                let link = Element::link(part.clone(), words, Action::Told(follow.clone(), to));
                let before = spans.rooms().filter(|at| *at < part.start).count() + place;
                let link = self.reconcile(Some(index), &link, id.indexed(FIRST_LINK + place), scope);
                children.insert(before.min(children.len()), link);
            }
        }
        children
    }

    fn update(&mut self, index: usize, element: &Element<M>) {
        let border = border_of(element);
        let epoch = self.epoch;
        if self.at(index).props.panel != element.panel {
            self.forget_sizes(index);
        }
        let node = self.at_mut(index);
        let reshaped = !same_shape(&node.kind, &element.kind)
            || node.style != element.style
            || node.border != border
            || node.props.panel != element.panel;
        let lists = builds_children(&element.kind);
        let rows_kept = same_rows(&node.kind, &element.kind);
        if !rows_kept {
            node.uneven = None;
            node.rows = (0, 0);
            node.cells = Vec::new();
            node.kept_for_focus = false;
        }
        if reshaped || lists {
            node.kind = element.kind.clone();
        }
        node.style = element.style;
        node.border = border;
        if node.handlers.is_some() || element.handlers.is_some() {
            node.handlers = element.handlers.clone();
            node.gist = node.gist.hearing(element.handlers.as_deref());
        }
        if !same_props(&node.props, element) {
            let mut props = props_of(element);
            if let (Content::Image(shown), Content::Image(source)) = (&node.props.content, &props.content)
                && let Some(kept) = shown.kept_over(source)
            {
                props.content = Content::Image(kept);
            }
            // As it was once it had made room for what's in it.
            if let (Content::Text(_), false) = (&node.props.content, reshaped) {
                props.content = node.props.content.clone();
            }
            node.gist = Gist::of(&props).hearing(element.handlers.as_deref());
            node.props = Arc::new(props);
        }
        let fits = node.by_first;
        if reshaped {
            node.by_first = false;
            node.placed = false;
            node.scroll = None;
            node.across = None;
        }
        node.rows_stale |= lists;
        let (id, scope) = (node.id, node.scope.clone());
        self.provide(index, &element.provides);
        let children = if holds_children(&element.kind) {
            let outside = self.context.len();
            self.context.extend(element.provides.iter().cloned());
            let children = self.reconcile_children(index, element, id, &scope);
            self.context.truncate(outside);
            children
        } else if rows_kept {
            std::mem::take(&mut self.at_mut(index).children)
        } else {
            Vec::new()
        };
        let old = std::mem::replace(&mut self.at_mut(index).children, children);
        let restructured = old != self.at(index).children;
        if restructured {
            for child in old {
                if self.slots[child].as_ref().is_some_and(|node| node.seen != epoch) {
                    self.orphans.push(child);
                }
            }
        }
        // What builds rows can't be compared, and may be as wide as they are.
        if reshaped || restructured || lists {
            self.mark(index, reshaped || restructured || fits);
        }
    }

    fn set_instances(&mut self, index: usize, instances: &[Instance<M>]) {
        if self.at(index).instances == instances {
            return;
        }
        let old = std::mem::replace(&mut self.at_mut(index).instances, instances.to_vec());
        for Instance { owner, .. } in old {
            let kept = instances.iter().any(|instance| instance.owner == owner);
            if !kept && self.owners.get(&owner) == Some(&index) {
                self.owners.remove(&owner);
                self.components.forget(owner);
            }
        }
        for instance in instances {
            self.owners.insert(instance.owner, index);
        }
    }

    fn adopt(&mut self, index: usize, parent: Option<usize>) {
        let old = self.at(index).parent;
        if old == parent {
            return;
        }
        if let Some(old) = old
            && let Some(node) = self.slots[old].as_mut()
        {
            node.children.retain(|child| *child != index);
            self.mark(old, true);
        }
        let was_on = self.surface(old);
        self.at_mut(index).parent = parent;
        if was_on.is_none() || was_on != self.surface(parent) {
            self.forget_sizes(index);
        }
        self.moved_under(index);
    }

    /// The panel that's around something, or None in there for the window. None if what was around it is gone.
    fn surface(&self, mut around: Option<usize>) -> Option<Option<usize>> {
        while let Some(at) = around {
            let node = self.slots[at].as_ref()?;
            if node.gist.has(Mark::Panel) {
                return Some(Some(at));
            }
            around = node.parent;
        }
        Some(None)
    }

    /// Panels and the window each have a size that `Length::Screen` is of, and pixels to keep to.
    fn forget_sizes(&mut self, index: usize) {
        let mut waiting = vec![index];
        while let Some(at) = waiting.pop() {
            let Some(node) = &mut self.slots[at] else { continue };
            node.measured.clear();
            node.dirty = true;
            waiting.extend(&node.children);
        }
    }

    /// What's provided where it is now may differ, and only what asked for some of it cares.
    fn moved_under(&mut self, index: usize) {
        let mut waiting = vec![index];
        while let Some(at) = waiting.pop() {
            let Some(node) = &self.slots[at] else { continue };
            waiting.extend(&node.children);
            for instance in &node.instances {
                self.components.moved(instance.owner);
            }
        }
    }

    fn new_epoch(&mut self) -> u64 {
        self.epochs += 1;
        self.epochs
    }

    fn enter(&mut self, list: usize) -> Outside {
        let handed_down = self.context_at(list, true);
        let epoch = self.new_epoch();
        Outside {
            boundary: self.boundary.replace(list),
            context: std::mem::replace(&mut self.context, handed_down),
            epoch: std::mem::replace(&mut self.epoch, epoch),
            orphans: std::mem::take(&mut self.orphans),
        }
    }

    fn leave(&mut self, outside: Outside) {
        self.flush_orphans();
        Outside { boundary: self.boundary, context: self.context, epoch: self.epoch, orphans: self.orphans } = outside;
    }

    fn flush_orphans(&mut self) {
        let epoch = self.epoch;
        for index in std::mem::take(&mut self.orphans) {
            if self.slots[index].as_ref().is_some_and(|node| node.seen != epoch) {
                self.unmount(index);
            }
        }
    }

    fn unmount(&mut self, index: usize) {
        let Some(node) = self.slots[index].take() else { return };
        for child in &node.children {
            if self.slots[*child].as_ref().is_some_and(|child| child.parent == Some(index)) {
                self.unmount(*child);
            }
        }
        if self.index.get(&node.id) == Some(&index) {
            self.index.remove(&node.id);
        }
        for Instance { owner, .. } in &node.instances {
            if self.owners.get(owner) == Some(&index) {
                self.owners.remove(owner);
                self.components.forget(*owner);
            }
        }
        self.emptied.push(index);
    }

    /// Measuring stops at a list, unless it's as wide as its rows are: nothing else outside depends on what they hold.
    fn mark(&mut self, index: usize, mut remeasure: bool) {
        let mut current = Some(index);
        while let Some(at) = current {
            if Some(at) == self.boundary {
                return;
            }
            let node = self.at_mut(at);
            if at != index && builds_children(&node.kind) && !node.by_first {
                remeasure = false;
            }
            if !remeasure && node.dirty {
                return;
            }
            node.dirty = true;
            if remeasure {
                node.measured.clear();
            }
            current = node.parent;
        }
    }

    pub(crate) fn invalidate(&mut self) {
        for node in self.slots.iter_mut().flatten() {
            node.measured.clear();
            node.dirty = true;
        }
    }

    /// A row that's out of view is only there for the focus.
    pub(crate) fn left(&mut self, id: NodeId) {
        let mut current = self.index.get(&id).copied();
        while let Some(at) = current {
            let node = self.at(at);
            current = node.parent;
            if node.kept_for_focus {
                self.mark(at, false);
            }
        }
    }

    pub(crate) fn scrolled(&mut self, id: NodeId) {
        if let Some(index) = self.index.get(&id).copied()
            && builds_children(&self.at(index).kind)
        {
            self.mark(index, false);
        }
    }

    pub(crate) fn row_span(&self, id: NodeId, row: usize) -> Option<(Axis, f64, f32)> {
        let node = self.at(*self.index.get(&id)?);
        match &node.kind {
            Kind::List { axis, count, extent, rows, .. } if row < *count => {
                let (start, extent) = match (&node.uneven, rows) {
                    (Some(uneven), _) => uneven.span(row)?,
                    (None, Rows::Tiled { min }) => {
                        let across = axis.cross(node.scroll?.viewport.size());
                        let line = row / tiles_across(across, *min, node.style.gap);
                        (line as f64 * pitch(*extent, node.style.gap), *extent)
                    }
                    (None, _) => (row as f64 * pitch(*extent, node.style.gap), *extent),
                };
                Some((*axis, start, extent))
            }
            Kind::Grid { rows, pinned_rows, .. } if row < rows.count() => {
                let pinned = rows.start((*pinned_rows).min(rows.count()));
                Some((Axis::Vertical, (rows.start(row) - pinned).max(0.0), rows.extent(row)))
            }
            _ => None,
        }
    }

    /// Whether a row of a grid stays put, so that it's always in view.
    pub(crate) fn is_pinned(&self, id: NodeId, row: usize) -> bool {
        let kind = self.index.get(&id).map(|index| &self.at(*index).kind);
        matches!(kind, Some(Kind::Grid { pinned_rows, .. }) if row < *pinned_rows)
    }

    /// Whether a grid or a list has as many as this, by the row and column.
    pub(crate) fn has_cell(&self, id: NodeId, (row, column): (usize, usize)) -> bool {
        match self.index.get(&id).map(|index| &self.at(*index).kind) {
            Some(Kind::Grid { rows, columns, .. }) => row < rows.count() && column < columns.count(),
            Some(Kind::List { count, .. }) => row < *count,
            _ => false,
        }
    }

    pub(crate) fn headings(&self, id: NodeId) -> usize {
        match self.index.get(&id).map(|index| &self.at(*index).kind) {
            Some(Kind::Grid { headings, .. }) => *headings,
            _ => 0,
        }
    }

    /// Nothing for one that's pinned, and None where there's no such column.
    pub(crate) fn column_span(&self, id: NodeId, column: usize) -> Option<Option<(f64, f32)>> {
        let node = self.at(*self.index.get(&id)?);
        let Kind::Grid { columns, pinned_columns, .. } = &node.kind else { return None };
        let pinned = columns.start((*pinned_columns).min(columns.count()));
        let span = || (columns.start(column) - pinned, columns.extent(column));
        (column < columns.count()).then(|| (column >= *pinned_columns).then(span))
    }

    pub(crate) fn needs_layout(&self, screen: Size) -> bool {
        self.root.is_some_and(|root| {
            let root = self.at(root);
            root.dirty || !root.placed || root.size != screen
        }) || self.over.is_some_and(|over| self.at(over).dirty || !self.at(over).placed)
    }
}
