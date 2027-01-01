use std::iter::{self, successors};

use crate::event::{Event, Key, Response};
use crate::geometry::Rect;
use crate::id::NodeId;
use crate::paint::projection::Projection;
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Content, Node};
use crate::ui::wishes::Wish;
use crate::ui::{Blink, Scope, Ui};

impl<M: Clone + 'static> Ui<M> {
    pub fn focused(&self) -> Option<NodeId> {
        self.focus
    }

    /// Whether keys are for the interface: something in it has the focus, or a dialog or a menu is open.
    pub fn takes_keys(&mut self) -> bool {
        self.refresh();
        self.keys_are_taken()
    }

    pub(super) fn keys_are_taken(&self) -> bool {
        self.focused_index().is_some() || self.scope().is_some() || self.layout.has(Mark::Dismisses)
    }

    pub fn focused_key(&mut self) -> Option<String> {
        self.refresh();
        let focused = self.focus?;
        self.layout.get(focused).and_then(|node| node.key.clone())
    }

    /// Scrolling a field into view lays everything out again, so what was known by its place has to be found again.
    pub(super) fn focus_at(&mut self, index: usize) -> Option<usize> {
        let id = self.layout.nodes[index].id;
        self.focus_pressed(id);
        self.layout.index.get(&id).copied()
    }

    /// What's pressed is in view already, and only comes further into it if all of it can.
    pub(super) fn focus_pressed(&mut self, id: NodeId) {
        self.give_focus(Some(id));
        if self.fits_in_view(id) {
            self.scroll_into_view(id);
        }
    }

    pub fn set_focus(&mut self, id: Option<NodeId>) {
        self.wishes.retain(|wish| !matches!(wish, Wish::Focus(_)));
        self.give_focus(id);
        let Some(id) = id.filter(|id| self.focus == Some(*id)) else { return };
        // One that hasn't been in has its caret at the end, and is better seen from the start.
        if self.edits.contains_key(&id) && !self.fits_in_view(id) {
            self.reveals_caret = true;
        } else {
            self.scroll_into_view(id);
        }
    }

    pub(super) fn give_focus(&mut self, id: Option<NodeId>) {
        if id.and_then(|id| self.layout.get(id)).is_some_and(|node| node.disabled) {
            return;
        }
        // The menu on text takes the focus only to give it back.
        if self.text_menu.is_none() {
            self.leave_field(id);
        }
        self.focus = id;
        self.steady();
        self.reading_on = false;
    }

    /// Moves the focus to the element with this key. False if there's none that can have it yet. One that `update` is
    /// only about to show gets it as it's shown.
    pub fn focus_key(&mut self, key: &str) -> bool {
        self.wish(Wish::Focus(key.to_owned()))
    }

    pub(super) fn focus_key_now(&mut self, key: &str) -> bool {
        let id = self.layout().find(key).filter(|node| !node.disabled).map(|node| node.id);
        if id.is_some() {
            self.set_focus(id);
        }
        id.is_some()
    }

    /// Something that has just opened keeps the focus, and gives it to this as it closes.
    pub(super) fn waits_for_scope(&mut self, key: &str, open: Option<NodeId>) -> bool {
        let Some(asked) = self.layout().find(key).map(|node| node.id) else { return false };
        let Some(scope) = self.scope().filter(|index| Some(self.layout.nodes[*index].id) != open) else { return false };
        if self.layout.index.get(&asked).is_some_and(|index| self.layout.is_within(*index, scope)) {
            return false;
        }
        let scope = self.layout.nodes[scope].id;
        if let Some(open) = self.scopes.iter_mut().find(|open| open.id == scope) {
            open.before = Some(asked);
        }
        true
    }

    pub(super) fn keep_focus_place(&mut self) {
        if let Some(focused) = self.focused_index().map(|index| &self.layout.nodes[index]) {
            self.focus_place = Some(focused.rect.clamp_into(&focused.clip).center());
        }
    }

    /// The panel the focus is on, or the window.
    fn home(&self) -> Option<usize> {
        self.focused_index().and_then(|index| self.layout.panel_of(index))
    }

    /// What's open and keeps the focus, where that is.
    pub(super) fn scope(&self) -> Option<usize> {
        self.scope_on(self.home())
    }

    /// What's open on a panel keeps nothing of the page from being used, or the other way round.
    fn scope_on(&self, panel: Option<usize>) -> Option<usize> {
        let open = self.scopes.iter().rev().filter_map(|open| self.layout.index.get(&open.id).copied());
        open.into_iter().find(|index| self.layout.panel_of(*index) == panel)
    }

    pub(super) fn is_in_scope(&self, index: usize) -> bool {
        self.scope_on(self.layout.panel_of(index)).is_none_or(|scope| self.layout.is_within(index, scope))
    }

    /// What's open and has to be answered, with what floats around it, such as the dimmed page behind a dialog.
    pub(super) fn answering(&self) -> Option<usize> {
        self.answering_on(self.home())
    }

    pub(super) fn answering_on(&self, panel: Option<usize>) -> Option<usize> {
        let scope = self.scope_on(panel)?;
        let nodes = &self.layout.nodes;
        let alone = |index: usize| {
            nodes[index].parent.filter(|parent| {
                !nodes[index].floating && nodes.iter().filter(|node| node.parent == Some(*parent)).count() == 1
            })
        };
        let around = successors(Some(scope), |index| alone(*index)).find(|index| nodes[*index].floating);
        Some(around.unwrap_or(scope))
    }

    pub(super) fn focus_order(&self) -> Vec<usize> {
        self.order_on(self.home())
    }

    fn order_on(&self, panel: Option<usize>) -> Vec<usize> {
        let scope = self.scope_on(panel);
        let here = self.layout.all_on(panel);
        let nodes = &self.layout.nodes;
        let moved = self.moved();
        let away = |index: usize| moved.as_ref().is_some_and(|moved| *moved.inside(index) == Projection::NOWHERE);
        let reachable = |index: &usize| {
            here.contains(index)
                && !nodes[*index].disabled
                && !away(*index)
                && scope.is_none_or(|scope| self.layout.is_within(*index, scope))
        };
        let entered = |(_, node): &(usize, &Node<M>)| !node.focusable && self.tree.natives.enters(&node.native);
        let natives = self.layout.marked(Mark::Native).filter(entered);
        let found = self.layout.marked(Mark::Focusable).chain(natives).map(|(index, _)| index);
        let mut order: Vec<usize> = found.filter(reachable).collect();
        order.sort_unstable();
        order
    }

    /// What Tab goes through: the page, or what's open and keeps the focus, with each panel that shows where it's written.
    fn tab_order(&self) -> Vec<usize> {
        let home = self.home();
        if !self.layout.has(Mark::Panel) {
            return self.order_on(home);
        }
        let moved = self.moved();
        let shows = |panel: usize| moved.as_ref().is_some_and(|moved| moved.seen_in(panel).is_some());
        self.order_through(home.filter(|_| self.scope().is_some()), &|panel| shows(panel) || Some(panel) == home)
    }

    fn order_through(&self, surface: Option<usize>, shows: &dyn Fn(usize) -> bool) -> Vec<usize> {
        let mut order = self.order_on(surface);
        let scope = self.scope_on(surface);
        let here = |parent: usize| {
            self.layout.panel_of(parent) == surface && scope.is_none_or(|scope| self.layout.is_within(parent, scope))
        };
        for (panel, node) in self.layout.marked(Mark::Panel).rev() {
            if shows(panel) && node.parent.is_some_and(here) {
                let at = order.partition_point(|index| *index < self.layout.written_before(panel));
                order.splice(at..at, self.order_through(Some(panel), shows));
            }
        }
        order
    }

    pub(super) fn tab(&mut self, forward: bool) -> bool {
        let order = self.tab_order();
        let Some(last) = order.len().checked_sub(1) else { return false };
        let place = self.focused_index().and_then(|focused| order.iter().position(|index| *index == focused));
        let next = match (place, forward) {
            (Some(place), true) if place < last => place + 1,
            (Some(place), false) if place > 0 => place - 1,
            (_, true) => 0,
            (_, false) => last,
        };
        let id = self.layout.nodes[order[next]].id;
        self.set_focus(Some(id));
        true
    }

    pub(super) fn sync_scopes(&mut self) {
        let present: Vec<NodeId> = self.layout.marked(Mark::Scope).map(|(_, node)| node.id).collect();
        for at in (0..self.scopes.len()).rev() {
            // One that's under another is still known, or two in the rows of a list could open each other for ever.
            let Scope { id, panel, .. } = self.scopes[at];
            if !present.contains(&id) && self.scopes[at + 1..].iter().all(|later| later.panel != panel) {
                self.close_scope(at);
            }
        }
        for id in present {
            if self.scopes.iter().any(|open| open.id == id) {
                continue;
            }
            let panel = self.layout.index.get(&id).and_then(|index| self.layout.panel_of(*index));
            let on = panel.map(|panel| self.layout.nodes[panel].id);
            self.scopes.push(Scope { id, before: self.focus, panel: on });
            // What opens on a panel leaves someone on the page be.
            if panel.is_some() && self.focused_index().is_some_and(|index| self.layout.panel_of(index) != panel) {
                continue;
            }
            let order = self.order_on(panel);
            let asking = order.iter().find(|index| self.layout.nodes[**index].autofocus);
            self.unseen = asking.map(|index| self.layout.nodes[*index].id);
            let first = asking.or(order.first());
            self.focus = first.map(|index| self.layout.nodes[*index].id);
        }
        self.focus_arrivals();
    }

    /// Gives back the focus, unless someone has gone on with the page while it was on a panel, or the other way round.
    fn close_scope(&mut self, at: usize) {
        let closed = self.scopes.remove(at);
        let there = |ui: &Self, id: &NodeId| ui.layout.index.contains_key(id);
        for later in at..self.scopes.len() {
            if self.scopes[later].before.is_none_or(|before| !there(self, &before)) {
                self.scopes[later].before = closed.before;
            }
        }
        let home = self.home().map(|panel| self.layout.nodes[panel].id);
        if self.focused_index().is_none() || home == closed.panel {
            self.focus = closed.before.filter(|before| there(self, before));
        }
    }

    fn focus_arrivals(&mut self) {
        let asking: Vec<NodeId> = self.layout.marked(Mark::Autofocus).map(|(_, node)| node.id).collect();
        let known = std::mem::replace(&mut self.autofocused, asking);
        // Rows of a list in a dialog come and go as it's scrolled or searched, and mustn't take the focus from it.
        if self.autofocused.iter().all(|id| known.contains(id))
            || self.scope().is_some()
            || self.scope_on(None).is_some()
        {
            return;
        }
        let panels = self.layout.marked(Mark::Panel).map(|(panel, _)| Some(panel));
        let free = iter::once(None).chain(panels).filter(|surface| self.scope_on(*surface).is_none());
        let order: Vec<usize> = free.flat_map(|surface| self.order_on(surface)).collect();
        let arrived = order.into_iter().map(|index| &self.layout.nodes[index]);
        let arrived = arrived.filter(|node| node.autofocus && !known.contains(&node.id)).map(|node| node.id).next();
        self.focus = arrived.or(self.focus);
    }

    pub(super) fn shown_focus(&self) -> Option<NodeId> {
        let is_field = |id: &NodeId| self.layout.get(*id).is_some_and(|node| matches!(node.content, Content::Input(_)));
        self.focus.filter(|id| !self.pointing || self.options.always_show_focus || is_field(id))
    }

    pub(super) fn follow_means(&mut self, event: &Event) {
        let pointing = match event {
            Event::PointerDown { .. } | Event::Secondary { .. } => true,
            Event::Nav(_) | Event::Activate | Event::Menu => false,
            Event::Key(Key::Tab | Key::Up | Key::Down | Key::Left | Key::Right) => false,
            _ => self.pointing,
        };
        self.undrawn |= pointing != self.pointing;
        self.pointing = pointing;
        if matches!(event, Event::PointerDown { .. } | Event::Key(_) | Event::Text(_) | Event::Compose(_)) {
            self.steady();
        }
    }

    pub(super) fn steady(&mut self) {
        self.undrawn |= self.blink.hidden;
        self.blink = Blink::default();
    }

    pub(super) fn focused_index(&self) -> Option<usize> {
        self.focus.and_then(|id| self.layout.index.get(&id).copied())
    }

    pub fn focusables(&mut self) -> Vec<(String, Rect, Rect)> {
        self.layout()
            .nodes
            .iter()
            .filter(|node| node.takes_focus())
            .filter_map(|node| Some((node.key.clone()?, node.rect, node.clip)))
            .collect()
    }

    pub(super) fn activate_focus(&mut self) -> Response<M> {
        let Some(index) = self.focused_index() else { return Response::ignored() };
        let node = &self.layout.nodes[index];
        let action = node.handlers.as_ref().filter(|_| !node.disabled).and_then(|handlers| handlers.press.clone());
        let mut messages = Vec::new();
        if let Some(action) = action {
            self.act(action, &mut messages);
        }
        Response { messages, consumed: true }
    }

    /// What going back would use: the nearest thing round the focus that takes it, or else the last there is.
    pub(super) fn goes_back(&self) -> Option<usize> {
        self.goes_back_to(|_| false)
    }

    pub(super) fn goes_back_to(&self, native: impl Fn(&Node<M>) -> bool) -> Option<usize> {
        let takes = |index: &usize| {
            let node = &self.layout.nodes[*index];
            let handlers = node.handlers.as_ref();
            native(node) || handlers.is_some_and(|handlers| handlers.back.is_some() || handlers.dismiss.is_some())
        };
        let mut around = successors(self.focused_index(), |index| self.layout.nodes[*index].parent);
        let last = |surface: Option<usize>| self.layout.all_on(surface).rev().find(takes);
        let seen = || {
            let moved = self.moved()?;
            let panels = self.layout.marked(Mark::Panel).map(|(panel, _)| panel).rev();
            panels.filter(|panel| moved.seen_in(*panel).is_some()).find_map(|panel| last(Some(panel)))
        };
        around.find(takes).or_else(|| last(self.home())).or_else(|| last(None)).or_else(seen)
    }

    pub(super) fn back(&mut self) -> Response<M> {
        let handlers = self.goes_back().and_then(|index| self.layout.nodes[index].handlers.as_ref());
        let Some(action) = handlers.and_then(|handlers| handlers.back.clone().or(handlers.dismiss.clone())) else {
            return Response::ignored();
        };
        let mut messages = Vec::new();
        self.act(action, &mut messages);
        Response { messages, consumed: true }
    }
}
