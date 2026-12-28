use std::sync::Arc;

use crate::event::{ItemOver, PointerId, Response};
use crate::geometry::Point;
use crate::id::NodeId;
use crate::paint::display::{DrawCommand, Interaction, display_list};
use crate::paint::projection::Projection;
use crate::ui::layout::{Node, ScrollInfo};
use crate::ui::{Track, Ui};

const LIFTED_OPACITY: f32 = 0.9;
/// How near to the end of something that scrolls an item has to be for it to.
const EDGE: f32 = 28.0;

pub(super) struct Lifted {
    pub id: NodeId,
    pub pointer: PointerId,
    item: Arc<str>,
    start: Point,
    at: Point,
    over: Option<NodeId>,
}

impl<M: Clone> Ui<M> {
    /// What's being dragged, as it was given to `drag_item`.
    pub fn dragged_item(&self) -> Option<&str> {
        self.lifted.as_ref().map(|lifted| &*lifted.item)
    }

    pub(super) fn lifts(&self, target: usize) -> Option<usize> {
        let lifts = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.item.is_some());
        self.nearest(target, lifts).filter(|index| !self.layout.nodes[*index].disabled)
    }

    pub(super) fn lift(&mut self, index: usize, pointer: PointerId, start: Point, at: Point) -> Response<M> {
        let node = &self.layout.nodes[index];
        let Some(item) = node.handlers.as_ref().and_then(|handlers| handlers.item.clone()) else {
            return Response::ignored();
        };
        self.lifted = Some(Lifted { id: node.id, pointer, item, start, at, over: None });
        self.presses.retain(|press| press.pointer != pointer);
        self.hover = None;
        self.move_lifted(at)
    }

    fn item_taker(&self, at: Point) -> Option<usize> {
        let takes = |node: &Node<M>| {
            !node.disabled && node.handlers.as_ref().is_some_and(|handlers| handlers.item_drop.is_some())
        };
        self.hit(at, |node| takes(node) || node.claims_pointer()).and_then(|index| self.nearest(index, takes))
    }

    fn item_over(&self, index: usize) -> Option<ItemOver> {
        let lifted = self.lifted.as_ref()?;
        let node = &self.layout.nodes[index];
        let within = self.local_point(index, lifted.at).unwrap_or(lifted.at);
        let position = Point::new(within.x - node.rect.x, within.y - node.rect.y);
        Some(ItemOver { item: lifted.item.clone(), position, size: node.rect.size() })
    }

    pub(super) fn move_lifted(&mut self, at: Point) -> Response<M> {
        let taker = self.item_taker(at);
        let over = taker.map(|index| self.layout.nodes[index].id);
        let Some(lifted) = &mut self.lifted else { return Response::ignored() };
        lifted.at = at;
        let before = std::mem::replace(&mut lifted.over, over);
        self.undrawn = true;
        let mut messages = Vec::new();
        if before != over {
            self.tell_item_over(before, None, &mut messages);
        }
        let place = taker.and_then(|index| self.item_over(index));
        self.tell_item_over(over, place.as_ref(), &mut messages);
        Response { messages, consumed: true }
    }

    fn tell_item_over(&mut self, id: Option<NodeId>, over: Option<&ItemOver>, messages: &mut Vec<M>) {
        let handlers = id.and_then(|id| self.layout.get(id)).and_then(|node| node.handlers.as_ref());
        if let Some(told) = handlers.and_then(|handlers| handlers.item_over.clone()) {
            self.act(told(over), messages);
        }
    }

    pub(super) fn drop_lifted(&mut self, at: Point) -> Response<M> {
        let taker = self.item_taker(at);
        if let Some(lifted) = &mut self.lifted {
            lifted.at = at;
        }
        let place = taker.and_then(|index| Some((index, self.item_over(index)?)));
        let mut response = self.put_back();
        let taken = place.and_then(|(index, over)| {
            let receive = self.layout.nodes[index].handlers.as_ref()?.item_drop.clone()?;
            Some(receive(&over))
        });
        if let Some(action) = taken {
            self.act(action, &mut response.messages);
        }
        response
    }

    pub(super) fn put_back(&mut self) -> Response<M> {
        let Some(lifted) = self.lifted.take() else { return Response::ignored() };
        self.undrawn = true;
        let mut messages = Vec::new();
        self.tell_item_over(lifted.over, None, &mut messages);
        Response { messages, consumed: true }
    }

    fn lifted_pulls(&self) -> Vec<(Track, f32)> {
        let Some(lifted) = &self.lifted else { return Vec::new() };
        let Some(under) = self.hit(lifted.at, |node| node.tracks().next().is_some()) else { return Vec::new() };
        let pull = |(index, info): (usize, ScrollInfo)| {
            let at = info.axis.of(lifted.at);
            let (start, end) = (info.axis.start(&info.viewport) + EDGE, info.axis.end(&info.viewport) - EDGE);
            let past = (at - end).max(0.0) - (start - at).max(0.0);
            let room = if past > 0.0 { info.max_offset() - info.offset } else { info.offset };
            let speed = self.pull(past);
            (past != 0.0 && room > 0.5).then(|| (self.track(index, &info), speed))
        };
        self.scroll_chain(under).into_iter().filter_map(pull).collect()
    }

    pub(super) fn lifted_scrolls(&self) -> bool {
        !self.lifted_pulls().is_empty()
    }

    /// Scrolls whatever an item is held near the end of.
    pub(super) fn pull_lifted(&mut self, seconds: f32, messages: &mut Vec<M>) {
        let pulls = self.lifted_pulls();
        if self.lifted.is_some() {
            self.keep_pulling(!pulls.is_empty(), seconds);
        }
        if pulls.is_empty() {
            return;
        }
        for (track, speed) in pulls {
            self.scroll_region(track, f64::from(speed * seconds));
        }
        self.refresh();
        if let Some(at) = self.lifted.as_ref().map(|lifted| lifted.at) {
            messages.extend(self.move_lifted(at).messages);
        }
    }

    pub(super) fn lifted_marks(&self) -> Vec<DrawCommand> {
        let Some(lifted) = &self.lifted else { return Vec::new() };
        let Some(index) = self.layout.index.get(&lifted.id).copied() else { return Vec::new() };
        let part = self.layout.part(index);
        let transform = Projection::translate(lifted.at - lifted.start);
        let mut commands = vec![DrawCommand::PushTransform { transform, opacity: LIFTED_OPACITY }];
        commands.extend(self.with_interaction(|interaction| {
            display_list(
                &part,
                &Interaction {
                    lifted: None,
                    marked: &|_| Vec::new(),
                    under: &|_| Vec::new(),
                    wide: &|_| f32::INFINITY,
                    editing: Vec::new(),
                    ..*interaction
                },
            )
        }));
        commands.push(DrawCommand::PopTransform);
        commands
    }
}
