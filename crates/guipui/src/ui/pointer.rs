use std::collections::HashSet;
use std::iter::successors;

use crate::component::Action;
use crate::element::handlers::{Handler, Handlers};
use crate::event::{
    Direction, Event, FilesOver, PointerButton, PointerEvent, PointerId, PointerKind, PointerPhase, Response, Swipe,
    SwipePhase,
};
use crate::file::File;
use crate::geometry::{Axis, Edge, Point};
use crate::id::NodeId;
use crate::paint::display::Moved;
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Content, Node, ScrollInfo};
use crate::ui::pace::Pace;
use crate::ui::{Asking, DRAG_SLOP, Press, STALE_PRESS_SECONDS, Swiping, Track, Ui};

const CARRY_SLOP: f32 = 4.0;

#[derive(Clone, Copy)]
pub(super) struct Pointing {
    pub phase: PointerPhase,
    pub cancelled: bool,
    pub pointer: PointerId,
    pub kind: PointerKind,
    pub button: PointerButton,
    pub clicks: u32,
    pub position: Point,
}

impl Press {
    fn pointing(&self, phase: PointerPhase, position: Point) -> Pointing {
        let Press { pointer, kind, clicks, .. } = *self;
        Pointing { phase, cancelled: false, pointer, kind, button: PointerButton::Main, clicks, position }
    }
}

impl<M: Clone + 'static> Ui<M> {
    fn unbent(&self, at: Point) -> Point {
        let Some((overlay, bend)) = self.shown_overlay().and_then(|overlay| Some((overlay, overlay.bend?))) else {
            return at;
        };
        let (width, height) = (self.size.width.max(1.0), self.size.height.max(1.0));
        let to = bend(Point::new(at.x / width, at.y / height), &overlay.effect.values);
        Point::new(to.x * width, to.y * height)
    }

    pub(super) fn unbend(&self, event: &mut Event) {
        match event {
            Event::PointerDown { position, .. }
            | Event::PointerMove { position, .. }
            | Event::PointerUp { position, .. }
            | Event::Secondary { position }
            | Event::Button { position, .. }
            | Event::Scroll { position, .. }
            | Event::Notch { position, .. }
            | Event::Fling { position, .. }
            | Event::Pinch { position, .. }
            | Event::FilesOver { position: Some(position) }
            | Event::FilesDropped { position: Some(position), .. } => *position = self.unbent(*position),
            _ => {}
        }
    }

    pub(super) fn tell(
        &mut self,
        from: Option<NodeId>,
        to: Option<NodeId>,
        pick: fn(&Handlers<M>) -> Option<&Handler<bool, M>>,
        messages: &mut Vec<M>,
    ) {
        let (left, entered) = (self.chain(from), self.chain(to));
        let handler_of =
            |ui: &Ui<M>, id: NodeId| ui.layout.get(id).and_then(|node| pick(node.handlers.as_deref()?).cloned());
        for id in left.iter().filter(|id| !entered.contains(id)) {
            if let Some(handler) = handler_of(self, *id) {
                self.act(handler(&false), messages);
            }
        }
        for id in entered.iter().filter(|id| !left.contains(id)) {
            if let Some(handler) = handler_of(self, *id) {
                self.act(handler(&true), messages);
            }
        }
    }

    fn pointer_event(&self, index: usize, pointing: Pointing) -> Option<Action<M>> {
        let node = &self.layout.nodes[index];
        let follow = node.handlers.as_ref().filter(|_| !node.disabled)?.pointer.as_ref()?;
        Some(follow(&self.pointer_on(index, pointing)))
    }

    pub(super) fn pointer_on(&self, index: usize, pointing: Pointing) -> PointerEvent {
        let Pointing { phase, cancelled, pointer, kind, button, clicks, position } = pointing;
        let node = &self.layout.nodes[index];
        PointerEvent {
            phase,
            cancelled,
            pointer,
            kind,
            button,
            clicks,
            pressure: self.pressures.get(&pointer).copied().unwrap_or(1.0),
            position,
            local: self.place_on(index, position),
            size: node.rect.size(),
            modifiers: self.modifiers,
        }
    }

    /// Up through what it's in, but not from what floats to what that came from.
    pub(super) fn nearest_under(&self, index: usize, accepts: impl Fn(&Node<M>) -> bool) -> Option<usize> {
        let nodes = &self.layout.nodes;
        successors(Some(index), |index| nodes[*index].drawn_in()).find(|index| accepts(&nodes[*index]))
    }

    pub(super) fn nearest(&self, index: usize, accepts: impl Fn(&Node<M>) -> bool) -> Option<usize> {
        let mut current = Some(index);
        while let Some(at) = current {
            if accepts(&self.layout.nodes[at]) {
                return Some(at);
            }
            current = self.layout.nodes[at].parent;
        }
        None
    }

    fn track_pointer(&mut self, hovered: usize, pointer: PointerId, kind: PointerKind, position: Point) -> Vec<M> {
        let tracks =
            |node: &Node<M>| !node.disabled && node.handlers.as_ref().is_some_and(|handlers| handlers.track.is_some());
        let mut messages = Vec::new();
        if let Some(index) = self.nearest(hovered, tracks) {
            let button = PointerButton::Main;
            let pointing =
                Pointing { phase: PointerPhase::Move, cancelled: false, pointer, kind, button, clicks: 0, position };
            let event = self.pointer_on(index, pointing);
            let track = self.layout.nodes[index].handlers.as_ref().and_then(|handlers| handlers.track.clone());
            if let Some(track) = track {
                self.act(track(&event), &mut messages);
            }
        }
        messages
    }

    fn explorable(&self, index: usize) -> bool {
        let handlers = |node: &Node<M>| node.handlers.clone().filter(|_| !node.disabled);
        let told = |index: usize| {
            handlers(&self.layout.nodes[index])
                .is_some_and(|handlers| handlers.hover.is_some() || handlers.track.is_some())
        };
        let pressed = handlers(&self.layout.nodes[index]).is_some_and(|handlers| handlers.press.is_some());
        told(index)
            || (!pressed
                && self
                    .nearest(index, |node| {
                        node.handlers
                            .as_ref()
                            .is_some_and(|handlers| handlers.hover.is_some() || handlers.track.is_some())
                    })
                    .is_some_and(told))
    }

    fn point_finger(&mut self, pointer: PointerId, kind: PointerKind, position: Point) -> Vec<M> {
        let under = self.hit(position, Node::claims_pointer).filter(|index| self.explorable(*index));
        self.hover = under.map(|index| self.layout.nodes[index].id);
        under.map(|index| self.track_pointer(index, pointer, kind, position)).unwrap_or_default()
    }

    fn file_taker(&self, position: Option<Point>) -> Option<usize> {
        self.file_place(position, |handlers| handlers.drop.is_some())
    }

    pub(super) fn files_at(&mut self, position: Option<Point>) -> Response<M> {
        let taker = self.file_taker(position);
        let near = self.file_place(position, |handlers| handlers.drop.is_some() || handlers.files_over.is_some());
        let over = if position.is_some() { near } else { taker.or(near) };
        let mut response = self.files_moved(over.map(|index| (self.layout.nodes[index].id, position)));
        response.consumed = taker.is_some();
        response
    }

    fn file_place(&self, position: Option<Point>, wanted: impl Fn(&Handlers<M>) -> bool) -> Option<usize> {
        let takes = |node: &Node<M>| !node.disabled && node.handlers.as_ref().is_some_and(|handlers| wanted(handlers));
        match position {
            Some(position) => self
                .hit(position, |node| takes(node) || node.claims_pointer())
                .and_then(|index| self.nearest(index, takes)),
            None => self.layout.marked(Mark::Files).rfind(|(_, node)| takes(node)).map(|(index, _)| index),
        }
    }

    pub(super) fn files_moved(&mut self, over: Option<(NodeId, Option<Point>)>) -> Response<M> {
        let mut messages = Vec::new();
        let before = std::mem::replace(&mut self.files_over, over);
        if before != over {
            let hearers = |over: Option<(NodeId, Option<Point>)>| self.chain(over.map(|(id, _)| id));
            let (left, under) = (hearers(before), hearers(over));
            let hears = |id: NodeId| self.layout.get(id)?.handlers.as_ref()?.files_over.clone();
            let gone = left.iter().filter(|id| !under.contains(id)).filter_map(|id| Some(hears(*id)?(None)));
            let at = over.and_then(|(_, at)| at);
            let there =
                under.iter().filter_map(|id| Some(hears(*id)?(Some(&self.files_on(*self.layout.index.get(id)?, at)))));
            let actions: Vec<_> = gone.chain(there).collect();
            for action in actions {
                self.act(action, &mut messages);
            }
        }
        Response { messages, consumed: over.is_some() }
    }

    fn files_on(&self, index: usize, at: Option<Point>) -> FilesOver {
        let position = at.map(|at| self.place_on(index, at));
        FilesOver { position, size: self.layout.nodes[index].rect.size() }
    }

    pub(super) fn files_dropped(&mut self, position: Option<Point>, files: &[File]) -> Response<M> {
        let taker = self.file_taker(position);
        let mut response = self.files_moved(None);
        let receive = |index: usize| {
            let drop = self.layout.nodes[index].handlers.as_ref()?.drop.as_ref()?;
            Some(drop(files, &self.files_on(index, position)))
        };
        if let Some(action) = taker.and_then(receive) {
            self.act(action, &mut response.messages);
            response.consumed = true;
        }
        response
    }

    pub(super) fn hit(&self, point: Point, accepts: impl Fn(&Node<M>) -> bool) -> Option<usize> {
        self.hit_on(None, self.moved().as_ref(), point, &accepts)
    }

    /// What's on a panel is found where the picture that shows it is, with whatever is over that in front. The point is of the
    /// panel, or of the window.
    fn hit_on(
        &self,
        panel: Option<usize>,
        moved: Option<&Moved<M>>,
        point: Point,
        accepts: &dyn Fn(&Node<M>) -> bool,
    ) -> Option<usize> {
        let all = self.layout.all_on(panel);
        let under = |index: usize, node: &Node<M>| match moved {
            None => node.contains(point),
            Some(moved) => self.shows_at(moved, index, point),
        };
        let nodes = self.layout.marked(Mark::Seen).rev().skip_while(|(index, _)| *index >= all.end);
        nodes.take_while(|(index, _)| *index >= all.start).filter(|(index, node)| under(*index, node)).find_map(
            |(index, node)| {
                let within = moved
                    .filter(|_| node.picture().is_some())
                    .into_iter()
                    .flat_map(|moved| moved.panels_at(index, point));
                let reached = |(panel, _): &(usize, Point)| {
                    self.layout.nodes[*panel].panel.as_ref().is_some_and(|mounted| mounted.reached)
                };
                let inner = within.filter(reached).find_map(|(panel, at)| self.hit_on(Some(panel), moved, at, accepts));
                inner.or_else(|| accepts(node).then_some(index))
            },
        )
    }

    /// The point is of the panel it's on, if it's on one.
    pub(super) fn shows_at(&self, moved: &Moved<M>, index: usize, point: Point) -> bool {
        let nodes = &self.layout.nodes;
        let at = |index: usize| moved.inside(index).inverse().and_then(|inverse| inverse.apply(point));
        if !at(index).is_some_and(|local| nodes[index].covers(local)) {
            return false;
        }
        let above = |index: usize| nodes[index].drawn_in();
        let turns = |index: &usize| nodes[*index].moves();
        let (mut clip, mut from) = (nodes[index].own_clip(), index);
        while let Some(turned) = successors(Some(from), |index| above(*index)).find(turns) {
            if !at(turned).is_some_and(|local| clip.contains(local)) {
                return false;
            }
            clip = nodes[turned].cut_around();
            match above(turned) {
                Some(parent) => from = parent,
                None => break,
            }
        }
        clip.contains(point)
    }

    /// Pressing where nothing takes the focus gives it up, which puts a phone's keyboard away. Something to press that
    /// doesn't take it, as in the list under a field, leaves it where it is.
    fn press_off(&mut self, target: Option<usize>) {
        let under = self.chain(target.map(|index| self.layout.nodes[index].id));
        let presses = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.press.is_some());
        let takes = |id: &NodeId| self.layout.get(*id).is_some_and(|node| node.takes_focus() || presses(node));
        if self.focus.is_some() && self.text_menu.is_none() && !under.iter().any(takes) {
            self.set_focus(None);
        }
    }

    /// What's open and closes at a press outside of it, where that press would be, and whether it's in that. What's open on a
    /// panel is no matter to the page, or the other way round unless the panel is seen in it.
    fn open_at(&self, position: Point) -> Option<(usize, bool)> {
        if !self.layout.has(Mark::Dismisses) {
            return None;
        }
        let moved = self.moved();
        let nodes = &self.layout.nodes;
        let opens: HashSet<usize> = self.layout.marked(Mark::Dismisses).map(|(index, _)| index).collect();
        let mut within: HashSet<NodeId> = HashSet::new();
        for (index, node) in nodes.iter().enumerate() {
            let around = node.parent.is_some_and(|parent| within.contains(&nodes[parent].id));
            if around || opens.contains(&index) {
                within.insert(node.id);
            }
        }
        let on_panel = |node: &Node<M>| node.gist.has(Mark::Panel);
        let mut under = self.hit(position, |node| node.is_there() || on_panel(node) || within.contains(&node.id));
        loop {
            let panel = under.and_then(|index| self.layout.panel_of(index));
            let here = self.layout.all_on(panel);
            if let Some(open) = here.rev().find(|index| opens.contains(index)) {
                return Some((open, under.is_some_and(|under| self.layout.is_within(under, open))));
            }
            under = Some(moved.as_ref()?.seen_in(panel?)?);
        }
    }

    fn dismiss_outside(&mut self, position: Point) -> Option<Response<M>> {
        let (open, _) = self.open_at(position).filter(|(_, inside)| !inside)?;
        let action = self.layout.nodes[open].handlers.as_ref()?.dismiss.clone()?;
        let mut messages = Vec::new();
        self.act(action, &mut messages);
        Some(Response { messages, consumed: true })
    }

    pub(super) fn secondary(&mut self, position: Point) -> Response<M> {
        if let Some(dismissed) = self.dismiss_outside(position) {
            return dismissed;
        }
        let asks = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.context.is_some());
        let under = self.hit(position, |node| node.is_there() || asks(node));
        // Trying to open one may lay it all out again.
        let id = under.map(|index| self.layout.nodes[index].id);
        if under.is_some_and(|index| self.open_text_menu(index, Some(position))) {
            return Response::consumed();
        }
        self.open_context(id, Some(position))
    }

    pub(super) fn menu(&mut self) -> Response<M> {
        let marked = || self.marked.as_ref().and_then(|marked| self.layout.index.get(&marked.id()).copied());
        let Some(index) = self.focused_index().or_else(marked) else { return Response::ignored() };
        let node = &self.layout.nodes[index];
        let id = node.id;
        if self.open_text_menu(index, None) {
            return Response::consumed();
        }
        self.open_context(Some(id), None)
    }

    /// In the middle of what's under it, unless a position is given.
    pub(super) fn open_context(&mut self, under: Option<NodeId>, position: Option<Point>) -> Response<M> {
        let index = under.and_then(|id| self.layout.index.get(&id).copied());
        let place = match (index, position) {
            (Some(index), Some(position)) => self.beside(index, position),
            (Some(index), None) => self.shown_inside(index).center(),
            (None, position) => position.unwrap_or_default(),
        };
        let open = self
            .chain(under)
            .into_iter()
            .filter_map(|id| self.layout.get(id).filter(|node| !node.disabled))
            .filter_map(|node| node.handlers.as_ref()?.context.clone())
            .map(|open| open(&place))
            .find(|action| !action.is_nothing());
        let Some(open) = open else { return Response::ignored() };
        let mut messages = Vec::new();
        self.act(open, &mut messages);
        Response { messages, consumed: true }
    }

    pub(super) fn pointer_down(&mut self, pointer: PointerId, position: Point, kind: PointerKind) -> Response<M> {
        self.just_pressed = true;
        self.pulling = 0.0;
        let mouse = kind.is_precise();
        let grabbed = if mouse { None } else { self.grab_handle(position) };
        if grabbed.is_none()
            && let Some(dismissed) = self.dismiss_outside(position)
        {
            return dismissed;
        }
        // A finger scrolls from anywhere, so it only takes hold of a bar it can see.
        let seen = |track: Track| kind.is_precise() || self.bar(track).shown > 0.0;
        let thumb = self.thumb_at(position).filter(|(track, _)| seen(*track));
        if let Some((track, held)) = thumb {
            self.scrolls.entry(track).or_default().velocity = 0.0;
            self.drag_thumb(track, held, position);
        }
        let mut target = grabbed.or_else(|| self.hit(position, Node::claims_pointer).filter(|_| thumb.is_none()));
        // A mouse doesn't scroll by dragging, so a list leaves its presses to what it's in.
        if let Some(index) = target.filter(|index| mouse && self.layout.nodes[*index].only_scrolls()) {
            let hears = |node: &Node<M>| node.claims_pointer() && !node.only_scrolls();
            target = self.nearest_under(index, hears).or(target);
        }
        let mut messages = Vec::new();
        let mut captured = false;
        self.by_finger &= !mouse;
        let target_id = target.map(|index| self.layout.nodes[index].id);
        // A finger may be here to scroll, so it's only heard once it lifts or stays.
        let editing = grabbed.is_some() || (mouse && target.is_some_and(|index| self.edit_press(index, position)));
        let target = target_id.and_then(|id| self.layout.index.get(&id).copied());
        let marking = mouse && target.is_some_and(|index| self.mark_press(index, position));
        let on_text = target.is_some_and(|index| self.is_text(index));
        if (mouse || !on_text) && !marking && self.text_menu.is_none() && self.marked.take().is_some() {
            self.undrawn = true;
        }
        if mouse && thumb.is_none() {
            self.press_off(target);
        }
        let selecting = editing || marking;
        if let Some(index) = target {
            if let Some(action) = self.pointer_event(
                index,
                Pointing {
                    phase: PointerPhase::Down,
                    cancelled: false,
                    pointer,
                    kind,
                    button: PointerButton::Main,
                    clicks: self.counted.count,
                    position,
                },
            ) {
                self.act(action, &mut messages);
                captured = true;
            }
            for (region, info) in self.scroll_chain(index) {
                self.scrolls.entry(self.track(region, &info)).or_default().velocity = 0.0;
            }
        }
        let stale = |press: &Press| press.idle >= STALE_PRESS_SECONDS && !press.captured && press.swiping.is_none();
        self.presses.retain(|press| press.pointer != pointer && !stale(press));
        let lets_go = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.let_go.is_some());
        let mut press = Press {
            clicks: self.counted.count,
            celled: None,
            pointer,
            start: position,
            last: position,
            kind,
            target: target.map(|index| self.layout.nodes[index].id),
            lets_go: target.and_then(|index| self.nearest(index, lets_go)).map(|index| self.layout.nodes[index].id),
            captured,
            selecting,
            placing: None,
            thumb,
            dragging: None,
            swiping: None,
            swiped: 0.0,
            pace: Pace::new(self.now),
            idle: 0.0,
            began: self.now,
            exploring: false,
            kept: !mouse && self.is_kept_at(position),
            asking: if mouse { Asking::Not } else { Asking::Waits },
        };
        if let Some(index) = target.filter(|_| mouse && !captured && !selecting && thumb.is_none()) {
            press.celled = self.press_cells(index, &press, &mut messages);
        }
        self.presses.push(press);
        if let Some(mut response) = self.begin_pinch(pointer) {
            response.messages.splice(0..0, messages);
            return response;
        }
        if !kind.is_precise() {
            messages.extend(self.point_finger(pointer, kind, position));
        }
        Response { messages, consumed: target.is_some() || thumb.is_some() }
    }

    pub(super) fn pointer_move(&mut self, pointer: PointerId, position: Point, kind: PointerKind) -> Response<M> {
        if self.pinches(pointer) {
            return self.follow_pinch(pointer, position);
        }
        if self.lifted.as_ref().is_some_and(|lifted| lifted.pointer == pointer) {
            return self.move_lifted(position);
        }
        let Some(press_index) = self.presses.iter().position(|press| press.pointer == pointer) else {
            if !kind.is_precise() {
                return Response::ignored();
            }
            let hovered = self.hit(position, Node::claims_pointer);
            let hovered_id = hovered.map(|index| self.layout.nodes[index].id);
            let moved_onto = hovered_id != self.hover;
            self.hover = hovered_id;
            self.panel_places = self.panels_now();
            self.hover_bar(Some(position));
            if self.options.focus_follows_pointer
                && moved_onto
                && hovered.is_some_and(|index| self.layout.nodes[index].takes_focus())
            {
                self.leave_field(hovered_id);
                self.focus = hovered_id;
            }
            let messages = hovered.map(|index| self.track_pointer(index, pointer, kind, position)).unwrap_or_default();
            return Response { messages, consumed: hovered.is_some() };
        };
        self.presses[press_index].idle = 0.0;
        let press = &self.presses[press_index];
        if !self.reaches(press, position) {
            return Response::consumed();
        }
        if let Some((track, held)) = press.thumb {
            self.presses[press_index].last = position;
            self.drag_thumb(track, held, position);
            return Response::consumed();
        }
        // What it began on may have been scrolled out of the list by now.
        if let Some(track) = press.dragging {
            return self.drag_region(press_index, track, position);
        }
        if press.swiping.is_some() {
            return self.follow_swipe(press_index, SwipePhase::Moved, position);
        }
        if self.drags_together(press) {
            self.presses[press_index].last = position;
            self.drag_together(position);
            return Response::consumed();
        }
        let Some(target) = press.target.and_then(|id| self.layout.index.get(&id).copied()) else {
            return Response::ignored();
        };
        if press.selecting {
            let placing = press.placing.is_some();
            self.presses[press_index].last = position;
            self.undrawn = true;
            if placing {
                self.carry_caret(press_index, target, position);
            } else {
                self.edit_drag(target, position);
                self.mark_drag(target, position);
            }
            return Response::consumed();
        }
        let steady = press.kind.is_precise() || self.now - press.began >= self.hold_seconds();
        if steady
            && !press.captured
            && (position - press.start).length() >= CARRY_SLOP
            && let Some(index) = self.lifts(target)
        {
            let start = press.start;
            return self.lift(index, pointer, start, position);
        }
        if press.kind.is_precise()
            && (position - press.start).length() >= CARRY_SLOP
            && let Some(files) = self.carried_from(target)
        {
            let response = self.pointer_cancel(pointer);
            self.carried_out = Some(files).filter(|files| !files.is_empty());
            return response;
        }
        if press.celled.is_some() {
            let mut messages = Vec::new();
            self.drag_cells(press_index, position, &mut messages);
            return Response { messages, consumed: true };
        }
        if press.asking == Asking::Opened {
            return Response::consumed();
        }
        if press.captured {
            let action = self.pointer_event(target, press.pointing(PointerPhase::Move, position));
            self.presses[press_index].last = position;
            let mut messages = Vec::new();
            if let Some(action) = action {
                self.act(action, &mut messages);
            }
            return Response { messages, consumed: true };
        }
        if press.exploring {
            return Response { messages: self.point_finger(pointer, kind, position), consumed: true };
        }
        let travelled = position - press.start;
        if travelled.length() < DRAG_SLOP {
            return Response::consumed();
        }
        self.presses[press_index].asking = Asking::Not;
        let press = &self.presses[press_index];
        if press.kept {
            return Response::consumed();
        }
        let explores = !press.kind.is_precise() && self.explorable(target);
        if !explores && let Some(swiping) = self.swiper(target, press, position) {
            self.hover = None;
            self.presses[press_index].swiping = Some(swiping);
            return self.follow_swipe(press_index, SwipePhase::Began, position);
        }
        if press.kind.is_precise() {
            return Response::consumed();
        }
        let chain = self.scroll_chain(target);
        let along = |(region, info): &&(usize, ScrollInfo)| {
            let went = self.own_way(Some(*region), press.start, position);
            info.axis.of(went).abs() >= info.axis.other().of(went).abs()
        };
        let held = self.now - press.began >= self.hold_seconds();
        let way = chain.iter().find(along);
        if (held || way.is_none()) && self.explorable(target) {
            self.presses[press_index].exploring = true;
            return Response { messages: self.point_finger(pointer, kind, position), consumed: true };
        }
        let Some((region, info)) = way.or(chain.first()) else {
            return Response::consumed();
        };
        let track = self.track(*region, info);
        self.hover = None;
        let press = &mut self.presses[press_index];
        (press.dragging, press.last) = (Some(track), press.start);
        self.drag_region(press_index, track, position)
    }

    fn is_kept_at(&self, position: Point) -> bool {
        let front = self.hit(position, |node| node.claims_pointer() || node.is_scene() || node.keeps_drags);
        successors(front, |index| self.layout.nodes[*index].parent).any(|index| self.layout.nodes[index].keeps_drags)
    }

    /// Whether what this pointer does is for something that scrolls or is swiped, and not for what it began on.
    pub fn is_dragging(&self, pointer: PointerId) -> bool {
        let drags = |press: &Press| press.pointer == pointer && (press.dragging.is_some() || press.swiping.is_some());
        self.presses.iter().any(drags)
    }

    fn drag_region(&mut self, press_index: usize, track: Track, position: Point) -> Response<M> {
        let from = std::mem::replace(&mut self.presses[press_index].last, position);
        let index = self.layout.index.get(&track.0).copied();
        let amount = -track.1.of(self.own_way(index, from, position));
        let leftover = self.scroll_region(track, f64::from(amount)) as f32;
        let went = amount - leftover;
        let went = index.map_or(went, |index| self.steadied(index, went, [from, position], track.1));
        self.presses[press_index].pace.went(went);
        Response::consumed()
    }

    /// The nearest that listens for this way, unless something nearer has yet to scroll that far.
    fn swiper(&self, target: usize, press: &Press, position: Point) -> Option<Swiping> {
        let mut current = Some(target);
        while let Some(index) = current {
            let node = &self.layout.nodes[index];
            let travelled = self.own_way(node.drawn_in(), press.start, position);
            let across = travelled.x.abs() >= travelled.y.abs();
            let axis = if across { Axis::Horizontal } else { Axis::Vertical };
            let moved = axis.of(travelled);
            let scrolls = |info: ScrollInfo| {
                let room = if moved < 0.0 { info.max_offset() - info.offset } else { info.offset };
                info.axis == axis && room > 0.5
            };
            if !press.kind.is_precise() && node.tracks().any(scrolls) {
                return None;
            }
            let near = |(edge, reach): (Edge, f32)| {
                let (rect, at) = (node.rect, self.own_point(index, press.start));
                reach
                    >= match edge {
                        Edge::Left => at.x - rect.x,
                        Edge::Right => rect.x + rect.width - at.x,
                        Edge::Top => at.y - rect.y,
                        Edge::Bottom => rect.y + rect.height - at.y,
                    }
            };
            let handlers = node.handlers.as_ref().filter(|_| !node.disabled);
            let found = handlers.and_then(|handlers| {
                let mut swipes = handlers.swipes.iter();
                swipes.find(|swiper| swiper.way.takes(axis, moved) && swiper.from.is_none_or(near))
            });
            if let Some(swiper) = found {
                return Some(Swiping { id: node.id, way: swiper.way, from: swiper.from });
            }
            current = node.drawn_in();
        }
        None
    }

    fn follow_swipe(&mut self, press_index: usize, phase: SwipePhase, position: Point) -> Response<M> {
        let Press { swiping, start, last, .. } = self.presses[press_index];
        let Some(swiping) = swiping else { return Response::ignored() };
        // It may move as it's swiped, and what it's in doesn't.
        let around = self.layout.get(swiping.id).and_then(|node| node.drawn_in());
        let axis = swiping.way.axis();
        let went = axis.of(self.own_way(around, last, position));
        let moved = axis.of(self.own_way(around, start, position));
        let round = around.map_or(0.0, |around| self.round(around, axis));
        // More than half way round, the short way to where it began is the other way.
        let moved = match phase {
            SwipePhase::Began => moved,
            _ if round > 0.0 => moved + ((self.presses[press_index].swiped + went - moved) / round).round() * round,
            _ => moved,
        };
        let steady = around.map_or(went, |around| self.steadied(around, went, [last, position], axis));
        let press = &mut self.presses[press_index];
        press.pace.went(steady);
        press.swiped = moved;
        press.last = position;
        let speed = press.pace.speed(self.now);
        let mut messages = Vec::new();
        let action = self.layout.get(swiping.id).and_then(|node| {
            let mut swipes = node.handlers.as_ref()?.swipes.iter();
            let swiper = swipes.find(|swiper| swiper.way == swiping.way && swiper.from == swiping.from)?;
            let size = node.rect.size();
            Some((swiper.follow)(&Swipe { phase, way: swiping.way, moved, speed, position, size }))
        });
        if let Some(action) = action {
            self.act(action, &mut messages);
        }
        Response { messages, consumed: true }
    }

    pub(super) fn pointer_up(&mut self, pointer: PointerId, position: Point) -> Response<M> {
        if self.pinches(pointer) {
            self.pinching = None;
            return Response::consumed();
        }
        if self.lifted.as_ref().is_some_and(|lifted| lifted.pointer == pointer) {
            return self.drop_lifted(position);
        }
        let Some(press_index) = self.presses.iter().position(|press| press.pointer == pointer) else {
            return Response::ignored();
        };
        // Past the horizon it's let go of where it last was, which isn't a press there.
        let (at, position) = (
            position,
            if self.reaches(&self.presses[press_index], position) { position } else { self.presses[press_index].last },
        );
        if self.presses[press_index].swiping.is_some() {
            let response = self.follow_swipe(press_index, SwipePhase::Ended, position);
            self.presses.remove(press_index);
            return response;
        }
        let press = self.presses.remove(press_index);
        if press.asking == Asking::Opened {
            return Response::consumed();
        }
        if let Some(region) = press.dragging {
            self.scrolls.entry(region).or_default().velocity = press.pace.speed(self.now);
            return Response::consumed();
        }
        if press.thumb.is_some() {
            self.hover_bar((press.kind.is_precise()).then_some(position));
            return Response::consumed();
        }
        if press.exploring {
            return Response::consumed();
        }
        if self.holds_for_menu(&press) {
            let opened = self.open_context(press.target, Some(press.start));
            if opened.consumed {
                return opened;
            }
        }
        let mut messages = Vec::new();
        self.release_cells(&press, false, &mut messages);
        let Some(target) = press.target else {
            self.press_off(None);
            return Response::ignored();
        };
        if let Some(index) = self.layout.index.get(&target).copied().filter(|index| self.is_text(*index))
            && !press.kind.is_precise()
        {
            if press.selecting {
                self.release_text(index, press.placing);
                return Response::consumed();
            }
            self.tap_text(index, position);
        }
        if !press.kind.is_precise() {
            self.press_off(self.layout.index.get(&target).copied());
            if let Some(index) = self.layout.index.get(&target).copied().filter(|_| !press.captured) {
                self.tap_cells(index, &press, &mut messages);
            }
        }
        if press.captured
            && let Some(index) = self.layout.index.get(&target).copied()
            && let Some(action) = self.pointer_event(index, press.pointing(PointerPhase::Up, position))
        {
            self.act(action, &mut messages);
        }
        self.tell_let_go(&press, &mut messages);
        let pressed = self.layout.index.get(&target).copied().and_then(|index| {
            let node = &self.layout.nodes[index];
            let inside = match self.moved() {
                Some(moved) => {
                    let on = moved.onto(self.layout.panel_of(index), at);
                    on.is_some_and(|at| self.shows_at(&moved, index, at))
                }
                None => node.contains(at),
            };
            inside.then_some(node)
        });
        let handlers = pressed.filter(|node| !node.disabled).and_then(|node| node.handlers.as_ref());
        let action = handlers.and_then(|handlers| handlers.press.clone());
        let double = handlers.and_then(|handlers| handlers.double.clone()).filter(|_| press.clicks.is_multiple_of(2));
        // A field took it already, unless the press only added a cursor there.
        if pressed.is_some_and(|node| node.takes_focus() && !matches!(node.content, Content::Input(_))) {
            self.leave_field(Some(target));
            self.focus = Some(target);
            self.report_before(action.as_ref(), &mut messages);
        }
        if let Some(action) = action {
            self.act(action, &mut messages);
        }
        if let Some(double) = double {
            self.act(double, &mut messages);
        }
        Response { messages, consumed: true }
    }

    /// What's typed in a field may be taken as the focus leaves it, which has to be before a press that saves it.
    pub(super) fn report_before(&mut self, press: Option<&Action<M>>, messages: &mut Vec<M>) {
        if !press.is_some_and(Action::moves_focus) {
            self.report(messages);
        }
    }

    fn tell_let_go(&mut self, press: &Press, messages: &mut Vec<M>) {
        let Some(target) = press.target.filter(|_| press.captured) else { return };
        // What was held may be gone, but not what listens around it.
        let action = self.on_let_go(target).or_else(|| self.on_let_go(press.lets_go?));
        if let Some(action) = action {
            self.act(action, messages);
        }
    }

    fn on_let_go(&self, id: NodeId) -> Option<Action<M>> {
        let nodes = self.chain(Some(id)).into_iter().filter_map(|id| self.layout.get(id));
        nodes.filter(|node| !node.disabled).find_map(|node| node.handlers.as_ref()?.let_go.clone())
    }

    /// Something that changes at once is let go of at once.
    pub(super) fn at_once(&self, id: NodeId, action: Action<M>) -> Action<M> {
        match self.on_let_go(id).filter(|_| !action.is_nothing()) {
            Some(let_go) => Action::Batch(vec![action, let_go]),
            None => action,
        }
    }

    pub(super) fn steer(&self, node: &Node<M>, direction: Direction) -> Option<Action<M>> {
        node.handlers.as_ref()?.nav.as_ref()?(&direction).map(|action| self.at_once(node.id, action))
    }

    pub(super) fn pointer_cancel(&mut self, pointer: PointerId) -> Response<M> {
        if self.pinches(pointer) {
            self.pinching = None;
            return Response::consumed();
        }
        if self.lifted.as_ref().is_some_and(|lifted| lifted.pointer == pointer) {
            return self.put_back();
        }
        let Some(press_index) = self.presses.iter().position(|press| press.pointer == pointer) else {
            return Response::ignored();
        };
        if self.presses[press_index].swiping.is_some() {
            let response = self.follow_swipe(press_index, SwipePhase::Cancelled, self.presses[press_index].last);
            self.presses.remove(press_index);
            return response;
        }
        let press = self.presses.remove(press_index);
        let mut messages = Vec::new();
        self.release_cells(&press, true, &mut messages);
        if press.captured
            && let Some(index) = press.target.and_then(|target| self.layout.index.get(&target).copied())
            && let Some(action) =
                self.pointer_event(index, Pointing { cancelled: true, ..press.pointing(PointerPhase::Up, press.last) })
        {
            self.act(action, &mut messages);
        }
        self.tell_let_go(&press, &mut messages);
        Response { messages, consumed: true }
    }

    fn carried_from(&self, index: usize) -> Option<Vec<File>> {
        let carries = |node: &Node<M>| node.handlers.as_ref().is_some_and(|handlers| handlers.carry.is_some());
        let index = self.nearest(index, carries).filter(|index| !self.layout.nodes[*index].disabled)?;
        self.layout.nodes[index].handlers.as_ref()?.carry.as_ref().map(|files| files())
    }

    /// Whether something at this point would take a press, or it belongs to what's behind the interface. While something is
    /// open that a press outside of it closes, that's everywhere.
    pub fn claims(&mut self, point: Point) -> bool {
        self.refresh();
        self.open_at(point).is_some() || self.hit(point, Node::claims_pointer).is_some()
    }

    /// As `claims`, but a press on something that brings its own drawing is for that, whatever scrolls or is hovered around it.
    pub fn claims_press(&mut self, point: Point) -> bool {
        self.refresh();
        if self.open_at(point).is_some() {
            return true;
        }
        let Some(front) = self.hit(point, |node| node.claims_pointer() || node.is_scene()) else { return false };
        // A scene can have something to press under it, as where it's the light over a page.
        let pressed = self.hit(point, Node::claims_pointer);
        let nodes = &self.layout.nodes;
        let acts = |from: usize| {
            successors(Some(from), |index| nodes[*index].parent).any(|index| nodes[index].acts_on_press())
        };
        !nodes[front].is_scene() || acts(front) || pressed.is_some_and(acts)
    }

    /// Whether anything that shows has `on_dismiss`, as a menu does while it's open.
    pub fn is_open(&mut self) -> bool {
        self.refresh();
        let moved = self.moved();
        let seen = |panel: usize| moved.as_ref().is_some_and(|moved| moved.seen_in(panel).is_some());
        self.layout.marked(Mark::Dismisses).any(|(index, _)| self.layout.panel_of(index).is_none_or(seen))
    }

    /// Whether files dropped at this point would be taken.
    pub fn takes_files(&mut self, point: Point) -> bool {
        self.refresh();
        self.file_place(Some(point), |handlers| handlers.drop.is_some() || handlers.files_over.is_some()).is_some()
    }

    pub fn key_at(&mut self, point: Point) -> Option<String> {
        self.refresh();
        let mut current = self.hit(point, Node::claims_pointer);
        while let Some(index) = current {
            let node = &self.layout.nodes[index];
            if let Some(key) = &node.key {
                return Some(key.clone());
            }
            current = node.parent;
        }
        None
    }
}
