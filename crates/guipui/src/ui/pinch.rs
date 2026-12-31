use crate::event::{Pinch, PointerId, PointerKind, Response};
use crate::geometry::Point;
use crate::id::NodeId;
use crate::ui::Ui;
use crate::ui::layout::Node;

/// Two fingers on something that hears of pinches.
pub(super) struct Pinching {
    id: NodeId,
    fingers: [(PointerId, Point); 2],
}

impl<M: Clone + 'static> Ui<M> {
    fn pinched(&self, index: usize) -> Option<usize> {
        let hears =
            |node: &Node<M>| !node.disabled && node.handlers.as_ref().is_some_and(|handlers| handlers.pinch.is_some());
        self.nearest(index, hears)
    }

    /// If this is a second finger on something that hears of pinches, neither does anything else from now on.
    pub(super) fn begin_pinch(&mut self, pointer: PointerId) -> Option<Response<M>> {
        let touches = |target: Option<NodeId>| {
            let index = self.layout.index.get(&target?).copied()?;
            Some(self.layout.nodes[self.pinched(index)?].id)
        };
        let press = self.presses.iter().find(|press| press.pointer == pointer)?;
        let id = touches(press.target).filter(|_| press.kind == PointerKind::Touch)?;
        let other = self.presses.iter().find(|other| {
            other.pointer != pointer && other.kind == PointerKind::Touch && touches(other.target) == Some(id)
        })?;
        let fingers = [(other.pointer, other.last), (pointer, press.last)];
        let mut response = self.pointer_cancel(other.pointer);
        response.merge(self.pointer_cancel(pointer));
        self.pinching = Some(Pinching { id, fingers });
        response.consumed = true;
        Some(response)
    }

    pub(super) fn pinches(&self, pointer: PointerId) -> bool {
        self.pinching.as_ref().is_some_and(|pinching| pinching.fingers.iter().any(|(id, _)| *id == pointer))
    }

    pub(super) fn follow_pinch(&mut self, pointer: PointerId, position: Point) -> Response<M> {
        let Some(pinching) = &mut self.pinching else { return Response::ignored() };
        let spread = |[(_, first), (_, second)]: [(PointerId, Point); 2]| (second - first).length().max(1.0);
        let middle = |[(_, first), (_, second)]: [(PointerId, Point); 2]| {
            Point::new((first.x + second.x) * 0.5, (first.y + second.y) * 0.5)
        };
        let before = pinching.fingers;
        for finger in pinching.fingers.iter_mut().filter(|(id, _)| *id == pointer) {
            finger.1 = position;
        }
        let (now, id) = (pinching.fingers, pinching.id);
        let Some(index) = self.layout.index.get(&id).copied() else { return Response::consumed() };
        self.tell_pinch(index, spread(now) / spread(before), middle(now), middle(now) - middle(before))
    }

    pub(super) fn pinch_at(&mut self, position: Point, by: f32) -> Response<M> {
        let under = self.hit(position, Node::claims_pointer);
        match under.and_then(|index| self.pinched(index)) {
            Some(index) => self.tell_pinch(index, by, position, Point::ZERO),
            None => Response::ignored(),
        }
    }

    fn tell_pinch(&mut self, index: usize, by: f32, position: Point, moved: Point) -> Response<M> {
        let node = &self.layout.nodes[index];
        let within = self.local_point(index, position).unwrap_or(position);
        let position = Point::new(within.x - node.rect.x, within.y - node.rect.y);
        let pinch = Pinch { by, position, moved, size: node.rect.size() };
        match node.handlers.as_ref().and_then(|handlers| handlers.pinch.clone()) {
            Some(told) => self.answer(told(&pinch)),
            None => Response::ignored(),
        }
    }
}
