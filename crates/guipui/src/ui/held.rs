//! Buttons other than the main one, keys as they go down and come up, and presses in quick succession.

use crate::element::handlers::Handler;
use crate::event::{Key, KeyChange, PointerButton, PointerEvent, PointerId, PointerKind, PointerPhase, Response};
use crate::geometry::Point;
use crate::id::NodeId;
use crate::ui::layout::Node;
use crate::ui::layout::marks::Mark;
use crate::ui::pointer::Pointing;
use crate::ui::{Held, Presses, Ui};

const SAME_PLACE: f32 = 4.0;
const SAME_PLACE_BY_FINGER: f32 = 24.0;

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn count_press(&mut self, button: PointerButton, position: Point, kind: PointerKind) {
        let Presses { button: last, at, position: before, count } = self.counted;
        let near = if kind.is_precise() { SAME_PLACE } else { SAME_PLACE_BY_FINGER };
        let again = last == button && self.now - at < self.click_seconds() && (position - before).length() < near;
        self.counted = Presses { button, at: self.now, position, count: if again { count + 1 } else { 1 } };
    }

    pub(super) fn holds(&self, button: PointerButton) -> bool {
        self.held.iter().any(|held| held.button == button)
    }

    fn heard_by(&self, id: NodeId, button: PointerButton) -> Option<(usize, Handler<PointerEvent, M>)> {
        let index = self.layout.index.get(&id).copied()?;
        let handlers = self.layout.nodes[index].handlers.as_ref()?;
        let heard = handlers.buttons.iter().find(|(wanted, _)| *wanted == button);
        heard.map(|(_, follow)| (index, follow.clone()))
    }

    fn tell_held(&mut self, held: &Held, phase: PointerPhase, cancelled: bool, position: Point) -> Vec<M> {
        let Held { button, target, kind, clicks, .. } = *held;
        let mut messages = Vec::new();
        if let Some((index, follow)) = self.heard_by(target, button) {
            let pointing = Pointing { phase, cancelled, pointer: PointerId::MOUSE, kind, button, clicks, position };
            let event = self.pointer_on(index, pointing);
            self.act(follow(&event), &mut messages);
        }
        messages
    }

    pub(super) fn button_down(&mut self, button: PointerButton, position: Point, kind: PointerKind) -> Response<M> {
        let hears = |node: &Node<M>| {
            let handlers = node.handlers.as_ref().filter(|_| !node.disabled);
            handlers.is_some_and(|handlers| handlers.buttons.iter().any(|(wanted, _)| *wanted == button))
        };
        let under = self.hit(position, Node::claims_pointer).and_then(|index| self.nearest(index, hears));
        let Some(index) = under else { return Response::ignored() };
        self.count_press(button, position, kind);
        let target = self.layout.nodes[index].id;
        let held = Held { button, target, kind, last: position, clicks: self.counted.count };
        let messages = self.tell_held(&held, PointerPhase::Down, false, position);
        self.held.retain(|held| held.button != button);
        self.held.push(held);
        Response { messages, consumed: true }
    }

    pub(super) fn move_held(&mut self, position: Point) -> Response<M> {
        let mut response = Response::consumed();
        let mut held = std::mem::take(&mut self.held);
        for held in &mut held {
            held.last = position;
            response.messages.extend(self.tell_held(held, PointerPhase::Move, false, position));
        }
        self.held = held;
        response
    }

    pub(super) fn button_up(&mut self, button: PointerButton, position: Point) -> Response<M> {
        let Some(place) = self.held.iter().position(|held| held.button == button) else { return Response::ignored() };
        let held = self.held.remove(place);
        Response { messages: self.tell_held(&held, PointerPhase::Up, false, position), consumed: true }
    }

    pub(super) fn key_change(&mut self, change: KeyChange) -> Response<M> {
        let known = self.keys_down.iter().position(|(key, _)| *key == change.key);
        if known.is_some() == change.down {
            return Response::ignored();
        }
        let heard = known.map(|place| self.keys_down.remove(place).1);
        let within = self.chain(self.focused_index().map(|index| self.layout.nodes[index].id));
        let hears = |node: &&Node<M>| match &heard {
            Some(heard) => heard.contains(&node.id),
            None => !node.disabled && (within.is_empty() || within.contains(&node.id)),
        };
        let told = |node: &Node<M>| Some((node.id, node.handlers.as_ref()?.key_change.clone()?));
        let listening: Vec<_> =
            self.layout.marked(Mark::KeyChange).map(|(_, node)| node).filter(hears).filter_map(told).collect();
        if change.down {
            self.keys_down.push((change.key, listening.iter().map(|(id, _)| *id).collect()));
        }
        let mut messages = Vec::new();
        for (_, told) in listening {
            self.act(told(&change), &mut messages);
        }
        Response { messages, consumed: false }
    }

    pub(super) fn let_go(&mut self) -> Response<M> {
        let mut response = Response::ignored();
        for key in self.keys_down.iter().map(|(key, _)| *key).collect::<Vec<Key>>() {
            response.merge(self.key_change(KeyChange { key, down: false }));
        }
        for held in std::mem::take(&mut self.held) {
            let last = held.last;
            response.messages.extend(self.tell_held(&held, PointerPhase::Up, true, last));
        }
        response.merge(self.put_back());
        response
    }
}
