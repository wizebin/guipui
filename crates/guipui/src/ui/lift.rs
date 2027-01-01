use std::iter::successors;
use std::sync::Arc;

use crate::component::Action;
use crate::event::{ItemEnd, ItemOver, PointerId, Response};
use crate::geometry::{Point, Rect};
use crate::id::NodeId;
use crate::paint::display::{DrawCommand, Interaction, display_list};
use crate::paint::projection::Projection;
use crate::ui::layout::{Node, ScrollInfo};
use crate::ui::{Track, Ui};

const LIFTED_OPACITY: f32 = 0.95;
/// How many points longer the longest side is while it's carried, and how many its end swings at most. Points and not
/// parts, so that a wide row is lifted as gently as a card.
const LIFT: f32 = 9.0;
const SWING: f32 = 9.0;
/// How many points a second it's carried at to swing that far.
const SWINGS_AT: f32 = 900.0;
const STIFF: f32 = 420.0;
const DAMPED: f32 = 24.0;
/// How long one that nothing took is on its way back.
const RETURNS_IN: f32 = 0.18;
/// How near to the end of something that scrolls an item has to be for it to.
const EDGE: f32 = 28.0;

pub(super) struct Lifted {
    pub id: NodeId,
    pub pointer: PointerId,
    item: Arc<str>,
    /// Where it was taken hold of, on the panel it's on if there is one.
    start: Point,
    at: Point,
    over: Option<NodeId>,
    carried: Carried,
}

/// How far it's lifted, from 0 to 1 and a little past that as it springs up, and which way it swings, from -1 to 1.
#[derive(Clone, Copy, Default)]
struct Carried {
    height: f32,
    rising: f32,
    swing: f32,
    before: Point,
}

impl Carried {
    fn advance(&mut self, at: Point, seconds: f32, less_motion: bool) {
        if less_motion {
            (self.height, self.rising, self.swing) = (1.0, 0.0, 0.0);
            return;
        }
        // In short steps, as a late frame would throw the spring.
        let steps = (seconds / 0.008).ceil().max(1.0);
        let step = seconds / steps;
        for _ in 0..steps as usize {
            self.rising += ((1.0 - self.height) * STIFF - self.rising * DAMPED) * step;
            self.height += self.rising * step;
        }
        let speed = if seconds > 0.0 { (at.x - self.before.x) / seconds } else { 0.0 };
        let wanted = (speed / SWINGS_AT).clamp(-1.0, 1.0);
        self.swing += (wanted - self.swing) * (1.0 - (-10.0 * seconds).exp());
        self.before = at;
    }

    fn moves(&self) -> bool {
        (1.0 - self.height).abs() > 0.004 || self.rising.abs() > 0.05 || self.swing.abs() > 0.004
    }

    fn projection(&self, rect: &Rect, by: Point) -> Projection {
        let longest = rect.width.max(rect.height).max(1.0);
        let grown = 1.0 + LIFT / longest * self.height;
        let center = Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        Projection::translate(Point::new(-center.x, -center.y))
            .then(Projection::scale(Point::new(grown, grown)))
            .then(Projection::rotate(SWING / (longest / 2.0) * self.swing * self.height))
            .then(Projection::translate(center + by))
    }
}

/// Something that nothing took, on its way back to its place.
pub(super) struct Returning {
    pub id: NodeId,
    /// On the panel it's on, too.
    by: Point,
    carried: Carried,
    age: f32,
}

impl<M: Clone + 'static> Ui<M> {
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
        let told = node.handlers.as_ref().and_then(|handlers| handlers.item_lifted.clone());
        let carried = Carried { before: at, ..Carried::default() };
        let (id, start) = (node.id, self.beside(index, start));
        self.lifted = Some(Lifted { id, pointer, item, start, at, over: None, carried });
        self.returning = None;
        let mut messages = Vec::new();
        if let Some(told) = told {
            self.act(told(&true), &mut messages);
        }
        if let Some(place) = self.presses.iter().position(|press| press.pointer == pointer) {
            let press = self.presses.remove(place);
            self.release_cells(&press, true, &mut messages);
        }
        self.hover = None;
        messages.extend(self.move_lifted(at).messages);
        Response { messages, consumed: true }
    }

    /// What would take an item there, and then what's around it that would.
    fn item_takers(&self, at: Point) -> Vec<usize> {
        let takes = |node: &Node<M>| {
            !node.disabled && node.handlers.as_ref().is_some_and(|handlers| handlers.item_drop.is_some())
        };
        let first = self.hit(at, |node| takes(node) || node.claims_pointer());
        let first = first.and_then(|index| self.nearest(index, takes));
        let around = |index: &usize| self.layout.nodes[*index].parent.and_then(|parent| self.nearest(parent, takes));
        successors(first, around).collect()
    }

    fn item_over(&self, index: usize) -> Option<ItemOver> {
        let lifted = self.lifted.as_ref()?;
        let node = &self.layout.nodes[index];
        let position = self.place_on(index, lifted.at);
        Some(ItemOver { item: lifted.item.clone(), position, size: node.rect.size() })
    }

    pub(super) fn move_lifted(&mut self, at: Point) -> Response<M> {
        let takers = self.item_takers(at);
        let Some(lifted) = &mut self.lifted else { return Response::ignored() };
        lifted.at = at;
        let answer = |index: usize| {
            let told = self.layout.nodes[index].handlers.as_ref()?.item_over.as_ref()?;
            Some(told(Some(&self.item_over(index)?)))
        };
        let mut answers = takers.iter().map(|index| (*index, answer(*index)));
        let heard = answers.find(|(_, answer)| !answer.as_ref().is_some_and(Action::is_nothing));
        let (taker, action) = heard.unwrap_or((takers.first().copied().unwrap_or_default(), None));
        let over = (!takers.is_empty()).then(|| self.layout.nodes[taker].id);
        let before = self.lifted.as_mut().and_then(|lifted| std::mem::replace(&mut lifted.over, over));
        self.undrawn = true;
        let mut messages = Vec::new();
        if before != over {
            self.tell_item_left(before, &mut messages);
        }
        if let Some(action) = action {
            self.act(action, &mut messages);
        }
        Response { messages, consumed: true }
    }

    fn tell_item_left(&mut self, id: Option<NodeId>, messages: &mut Vec<M>) {
        let handlers = id.and_then(|id| self.layout.get(id)).and_then(|node| node.handlers.as_ref());
        if let Some(told) = handlers.and_then(|handlers| handlers.item_over.clone()) {
            self.act(told(None), messages);
        }
    }

    pub(super) fn drop_lifted(&mut self, at: Point) -> Response<M> {
        let takers = self.item_takers(at);
        if let Some(lifted) = &mut self.lifted {
            lifted.at = at;
        }
        let receive = |index: usize| {
            let receive = self.layout.nodes[index].handlers.as_ref()?.item_drop.as_ref()?;
            Some(receive(&self.item_over(index)?)).filter(|action| !action.is_nothing())
        };
        let taken = takers.into_iter().find_map(receive);
        let from = self.lifted.as_ref().and_then(|lifted| self.layout.get(lifted.id));
        let told = from.and_then(|node| node.handlers.as_ref()?.item_let_go.as_ref());
        let end = ItemEnd { position: at, taken: taken.is_some() };
        let heard = told.map(|told| told(&end)).filter(|action| !action.is_nothing());
        let mut response = self.put_back();
        if taken.is_some() || heard.is_some() {
            self.returning = None;
        }
        for action in [taken, heard].into_iter().flatten() {
            self.act(action, &mut response.messages);
        }
        response
    }

    pub(super) fn put_back(&mut self) -> Response<M> {
        let Some(lifted) = self.lifted.take() else { return Response::ignored() };
        self.undrawn = true;
        let mut messages = Vec::new();
        self.tell_item_left(lifted.over, &mut messages);
        let handlers = self.layout.get(lifted.id).and_then(|node| node.handlers.as_ref());
        if let Some(told) = handlers.and_then(|handlers| handlers.item_lifted.clone()) {
            self.act(told(&false), &mut messages);
        }
        if !self.preferences.less_motion {
            let index = self.layout.index.get(&lifted.id).copied();
            let by = index.map_or(Point::ZERO, |index| {
                self.short_way_beside(index, self.beside(index, lifted.at) - lifted.start)
            });
            self.returning = Some(Returning { id: lifted.id, by, carried: lifted.carried, age: 0.0 });
        }
        Response { messages, consumed: true }
    }

    pub(super) fn carry(&mut self, seconds: f32) {
        let less_motion = self.preferences.less_motion;
        if let Some(lifted) = &mut self.lifted {
            let before = lifted.carried.moves();
            lifted.carried.advance(lifted.at, seconds, less_motion);
            self.undrawn |= before || lifted.carried.moves();
        }
        if let Some(returning) = &mut self.returning {
            returning.age += seconds;
            self.undrawn = true;
        }
        if self.returning.as_ref().is_some_and(|returning| returning.age >= RETURNS_IN) {
            self.returning = None;
        }
    }

    pub(super) fn carrying(&self) -> bool {
        self.returning.is_some() || self.lifted.as_ref().is_some_and(|lifted| lifted.carried.moves())
    }

    /// What's drawn faint in its place, as it's drawn somewhere else.
    pub(super) fn away(&self) -> Option<NodeId> {
        let returning = || self.returning.as_ref().map(|returning| returning.id);
        self.lifted.as_ref().map(|lifted| lifted.id).or_else(returning)
    }

    fn lifted_pulls(&self) -> Vec<(Track, f32)> {
        let Some(lifted) = &self.lifted else { return Vec::new() };
        let Some(under) = self.hit(lifted.at, |node| node.tracks().next().is_some()) else { return Vec::new() };
        let pull = |(index, info): (usize, ScrollInfo)| {
            let at = info.axis.of(self.own_point(index, lifted.at));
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
            self.keep_pulling(&pulls, seconds);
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

    pub(super) fn lifted_marks(&self, panel: Option<usize>) -> Vec<DrawCommand> {
        let Some(id) = self.away() else { return Vec::new() };
        let Some(index) = self.layout.index.get(&id).copied() else { return Vec::new() };
        if self.layout.panel_of(index) != panel {
            return Vec::new();
        }
        let part = self.layout.part(index);
        let moved = self.moved();
        let around =
            self.layout.nodes[index].drawn_in().zip(moved.as_ref()).map(|(around, moved)| *moved.inside(around));
        let around = around.unwrap_or(Projection::IDENTITY);
        let rect = &around.bounds(&self.layout.nodes[index].rect).unwrap_or(self.layout.nodes[index].rect);
        let transform = if let Some(lifted) = &self.lifted {
            lifted.carried.projection(rect, self.beside(index, lifted.at) - lifted.start)
        } else if let Some(returning) = &self.returning {
            let left: f32 = (1.0 - returning.age / RETURNS_IN).clamp(0.0, 1.0);
            let left = left * left * (3.0 - 2.0 * left);
            let Carried { height, swing, .. } = returning.carried;
            let carried = Carried { height: height * left, swing: swing * left, ..returning.carried };
            carried.projection(rect, returning.by * left)
        } else {
            return Vec::new();
        };
        let transform = around.then(transform);
        let mut commands = vec![DrawCommand::PushTransform { transform, opacity: LIFTED_OPACITY, still: false }];
        commands.extend(self.with_interaction(|interaction| {
            display_list(
                &part,
                &Interaction {
                    lifted: None,
                    marked: &|_| Vec::new(),
                    under: &|_| Vec::new(),
                    wide: &|_| f32::INFINITY,
                    parts: &|_| Vec::new(),
                    editing: Vec::new(),
                    ..*interaction
                },
            )
        }));
        commands.push(DrawCommand::PopTransform);
        commands
    }
}
