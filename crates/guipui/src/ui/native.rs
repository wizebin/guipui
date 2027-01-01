use std::iter::successors;

use crate::event::Response;
use crate::geometry::{Axis, Point, Rect, Size};
use crate::id::NodeId;
use crate::native::{Data, NativeView, Natives, Ways, native_at};
use crate::paint::display::transforms;
use crate::paint::projection::Projection;

use crate::ui::Ui;
use crate::ui::layout::Node;
use crate::ui::layout::marks::Mark;

/// Nearer than this to an end is at it.
const AT_END: f64 = 0.5;

fn shown(rect: &Rect, moved: Option<&Projection>) -> Rect {
    if rect.is_empty() {
        return Rect::ZERO;
    }
    moved.map_or(Some(*rect), |moved| moved.bounds(rect)).unwrap_or(Rect::ZERO)
}

impl<M: Clone + 'static> Ui<M> {
    /// A host calls this first if it can show the views of `native` elements, and then puts them where `native_views` says,
    /// behind what it draws. Without it, what's in those elements is shown.
    pub fn set_natives(&mut self, natives: impl Into<Natives>) {
        let natives = natives.into();
        if natives != self.tree.natives {
            self.tree.natives = natives;
            self.tree.render_all();
            self.rebuild = true;
        }
    }

    /// Those there are now, in the order they're drawn.
    pub fn native_views(&mut self) -> Vec<NativeView> {
        self.refresh();
        let nodes = &self.layout.nodes;
        if !self.layout.has(Mark::Native) {
            return Vec::new();
        }
        let moved = self.with_interaction(|interaction| transforms(&self.layout, interaction));
        let moved = |index: usize| moved.as_ref().map(|moved| moved.inside(index));
        let scope = self.scope();
        let found = self.layout.marked(Mark::Native).filter(|(index, _)| self.layout.panel_of(*index).is_none());
        let found = found.filter_map(|(index, node)| {
            let native = node.native.clone().filter(|_| self.tree.natives.have(&node.native))?;
            let rect = shown(&node.rect, moved(index));
            let seen = shown(&node.visible_rect(), moved(index));
            let size = self.tree.size_of(node.id)?;
            let pixels = self.pixel_snap.unwrap_or(1.0);
            let whole = |along: f32| (along * pixels).ceil() / pixels;
            let over = nodes.iter().enumerate().skip(index + 1).filter(|(_, over)| over.is_there() && !over.disabled);
            let covers = over.filter(|(over, _)| !self.layout.is_within(*over, index));
            let covers = covers.map(|(over, node)| shown(&node.visible_rect(), moved(over)).intersect(&seen));
            Some(NativeView {
                id: node.id,
                key: node.key.clone(),
                label: node.semantics.as_ref().and_then(|semantics| semantics.label.clone()),
                native,
                rect,
                size: Size::new(whole(size.width), whole(size.height)),
                scale: if node.rect.width > 0.0 { rect.width / node.rect.width } else { 1.0 },
                seen,
                covers: covers.filter(|cover| !cover.is_empty()).collect(),
                ways: self.ways_around(node),
                reachable: !node.disabled && scope.is_none_or(|scope| self.layout.is_within(index, scope)),
            })
        });
        found.collect()
    }

    fn ways_around(&self, node: &Node<M>) -> Ways {
        let mut ways = Ways::default();
        for outer in successors(node.parent, |index| self.layout.nodes[*index].parent) {
            for info in self.layout.nodes[outer].tracks() {
                let state = self.scrolls.get(&(self.layout.nodes[outer].id, info.axis));
                ways.gliding |= state.is_some_and(|state| state.velocity != 0.0);
                let (back, on) = (info.offset > AT_END, info.offset < info.max_offset() - AT_END);
                match info.axis {
                    Axis::Vertical => (ways.up, ways.down) = (ways.up || on, ways.down || back),
                    Axis::Horizontal => (ways.left, ways.right) = (ways.left || on, ways.right || back),
                }
            }
        }
        ways
    }

    /// A host calls this with what a view says, for the `on_told` of its element with that name.
    pub fn native_told(&mut self, id: NodeId, name: &str, data: &Data) -> Response<M> {
        let handlers = self.layout().get(id).and_then(|node| node.handlers.as_ref());
        let heard = handlers.and_then(|handlers| handlers.told.iter().find(|(told, _)| **told == *name));
        let Some((_, told)) = heard.cloned() else { return Response::ignored() };
        self.answer(told(data))
    }

    pub fn is_native(&mut self, id: NodeId) -> bool {
        self.refresh();
        self.layout.get(id).is_some_and(|node| self.tree.natives.have(&node.native))
    }

    /// A host calls this as a view takes the focus, such as when it's touched. It's where it's wanted already, so nothing
    /// scrolls.
    pub fn native_focused(&mut self, id: NodeId) {
        if self.is_native(id) {
            self.give_focus(Some(id));
        }
    }

    /// The view a host has to ask first when the user goes back, before it gives the interface `Event::Back`. That's none
    /// while something is open over them, or once all of them are among `stayed`, having had nothing to go back to.
    pub fn native_back(&mut self, stayed: &[NodeId]) -> Option<NodeId> {
        self.refresh();
        let asks =
            |node: &Node<M>| self.tree.natives.have(&node.native) && node.is_visible() && !stayed.contains(&node.id);
        let node = &self.layout.nodes[self.goes_back_to(asks)?];
        asks(node).then_some(node.id)
    }

    /// The view that a finger put down at this point is for, if it's for one.
    pub fn native_at(&mut self, point: Point) -> Option<NativeView> {
        native_at(self.native_views().iter(), point).cloned()
    }
}
