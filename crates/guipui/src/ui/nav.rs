use crate::event::{Direction, Response};
use crate::geometry::{Point, Rect};
use crate::group::{AtEdge, Entry, Flow};
use crate::ui::Ui;
use crate::ui::layout::Node;
use crate::ui::scroll::scroll_step;

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn nav_target(&self, current: usize, direction: Direction) -> Option<usize> {
        let nodes = &self.layout.nodes;
        let mut member = current;
        loop {
            let group = self.group_of(member);
            let members = self.members(group);
            let rule = group.and_then(|group| nodes[group].group.as_ref());
            let flow = rule.map_or(Flow::Free, |rule| rule.flow);
            let next = match flow {
                Flow::List(axis) if axis == direction.axis() => {
                    let place = members.iter().position(|index| *index == member)?;
                    let next = if direction.forward() { place.checked_add(1) } else { place.checked_sub(1) };
                    next.and_then(|next| members.get(next).copied())
                }
                Flow::List(_) => None,
                Flow::Free => self.ahead(member, &members, direction, true),
            };
            if let Some(next) = next {
                return self.enter(next, direction, current, &members);
            }
            let root_edge = if self.options.nav_wraps { AtEdge::Wrap } else { AtEdge::Stop };
            let found = match rule.map_or(&root_edge, |rule| rule.at_edge(direction)) {
                AtEdge::Leave => {
                    member = group?;
                    continue;
                }
                AtEdge::Stop => None,
                AtEdge::Wrap => self.far_end(member, &members, flow, direction),
                AtEdge::To(key) => nodes.iter().position(|node| node.key.as_deref() == Some(&**key)),
            };
            let found = found.and_then(|found| self.enter(found, direction, current, &members));
            return found.or_else(|| self.aside(current, direction));
        }
    }

    fn aside(&self, current: usize, direction: Direction) -> Option<usize> {
        let group = self.group_of(current);
        let free = group.is_none_or(|group| self.layout.nodes[group].group.as_ref().is_some_and(is_free));
        let members = self.members(group);
        let found = free.then(|| self.ahead(current, &members, direction, false)).flatten()?;
        self.enter(found, direction, current, &members)
    }

    fn group_of(&self, index: usize) -> Option<usize> {
        let nodes = &self.layout.nodes;
        let scope = self.scope();
        let mut ancestor = nodes[index].parent;
        while let Some(at) = ancestor {
            if scope.is_some_and(|scope| !self.layout.is_within(at, scope)) {
                return None;
            }
            if nodes[at].group.is_some() {
                return Some(at);
            }
            ancestor = nodes[at].parent;
        }
        None
    }

    pub(super) fn members(&self, group: Option<usize>) -> Vec<usize> {
        let mut members: Vec<usize> = Vec::new();
        // Tab alone goes into the system's own views.
        for index in self.focus_order().into_iter().filter(|index| self.layout.nodes[*index].takes_focus()) {
            let mut member = index;
            let mut holder = self.group_of(member);
            while holder != group {
                let Some(inner) = holder else { break };
                member = inner;
                holder = self.group_of(inner);
            }
            if holder == group && !members.contains(&member) {
                members.push(member);
            }
        }
        members
    }

    fn shown(&self, index: usize) -> Rect {
        let node = &self.layout.nodes[index];
        self.part_inside(index, node.rect.clamp_into(&node.clip))
    }

    fn ahead(&self, from: usize, members: &[usize], direction: Direction, cone_only: bool) -> Option<usize> {
        let nodes = &self.layout.nodes;
        let axis = direction.axis();
        let region = self.region_of(from);
        let inside = |index: usize| region.is_some_and(|region| self.layout.is_within(index, region));
        let best = |within: bool| {
            let placed =
                |index: usize| if within { self.part_inside(index, nodes[index].rect) } else { self.shown(index) };
            let from_rect = placed(from);
            let pool = members.iter().copied().filter(|index| *index != from && inside(*index) == within);
            pool.filter_map(|index| {
                let hidden = nodes[index].visible_rect() != nodes[index].rect;
                let to = placed(index);
                let (score, in_cone) = nav_score(direction, &from_rect, &to)?;
                let cross = axis.other();
                let drift = (cross.of(to.center()) - cross.of(from_rect.center())).abs();
                (in_cone || !cone_only).then_some((score, hidden, drift, index))
            })
            .min_by(|first, second| {
                if (first.0 - second.0).abs() < 0.5 {
                    first.1.cmp(&second.1).then(first.2.total_cmp(&second.2))
                } else {
                    first.0.total_cmp(&second.0)
                }
            })
            .map(|(.., index)| index)
        };
        best(true).or_else(|| best(false))
    }

    fn reach(&self, index: usize, direction: Direction) -> f32 {
        let along = direction.axis().of(self.part_inside(index, self.layout.nodes[index].rect).center());
        if direction.forward() { along } else { -along }
    }

    fn lined_up(&self, index: usize, from: usize, direction: Direction) -> bool {
        let cross = direction.axis().other();
        let (rect, from) = (self.shown(index), self.shown(from));
        cross.start(&rect) < cross.end(&from) && cross.start(&from) < cross.end(&rect)
    }

    fn far_end(&self, from: usize, members: &[usize], flow: Flow, direction: Direction) -> Option<usize> {
        let others = members.iter().copied().filter(|index| *index != from);
        match flow {
            Flow::List(axis) if axis == direction.axis() => {
                let mut others = others;
                if direction.forward() { others.next() } else { others.next_back() }
            }
            Flow::List(_) => None,
            Flow::Free => {
                let behind = others.filter(|index| {
                    self.lined_up(*index, from, direction)
                        && self.reach(*index, direction) < self.reach(from, direction)
                });
                behind.min_by(|first, second| self.reach(*first, direction).total_cmp(&self.reach(*second, direction)))
            }
        }
    }

    fn enter(&self, target: usize, direction: Direction, from: usize, members: &[usize]) -> Option<usize> {
        let nodes = &self.layout.nodes;
        if nodes[target].takes_focus() {
            let region = self.region_of(target).filter(|region| !self.layout.is_within(from, *region));
            let near_end = region.and_then(|region| {
                let rows = members.iter().copied().filter(|index| {
                    nodes[*index].takes_focus()
                        && self.layout.is_within(*index, region)
                        && self.lined_up(*index, from, direction)
                });
                rows.min_by(|first, second| self.reach(*first, direction).total_cmp(&self.reach(*second, direction)))
            });
            return near_end.or(Some(target));
        }
        let rule = nodes[target].group.as_ref()?;
        let last = self.last_in.get(&nodes[target].id).and_then(|last| self.layout.index.get(last).copied());
        let last = last.filter(|last| nodes[*last].takes_focus() && self.layout.is_within(*last, target));
        if let (Entry::Last, Some(last)) = (rule.entry, last) {
            return Some(last);
        }
        let inner = self.members(Some(target));
        let nearest = || {
            let from_rect = self.shown(from);
            let apart = |index: &usize| {
                let to = self.shown(*index);
                let hidden = nodes[*index].visible_rect() != nodes[*index].rect;
                let score = nav_score(direction, &from_rect, &to).map(|(score, _)| score);
                (hidden, score.unwrap_or((to.center() - from_rect.center()).length() + 1.0e6))
            };
            inner.iter().copied().min_by(|first, second| {
                let (first, second) = (apart(first), apart(second));
                first.0.cmp(&second.0).then(first.1.total_cmp(&second.1))
            })
        };
        let pick = match (rule.entry, rule.flow) {
            (Entry::First, _) => inner.first().copied(),
            (_, Flow::List(axis)) if axis == direction.axis() => {
                if direction.forward() {
                    inner.first().copied()
                } else {
                    inner.last().copied()
                }
            }
            _ => nearest(),
        }?;
        self.enter(pick, direction, from, &inner)
    }

    pub(super) fn remember_focus(&mut self) {
        let Some(focused) = self.focused_index() else { return };
        let id = self.layout.nodes[focused].id;
        let mut group = self.group_of(focused);
        while let Some(at) = group {
            self.last_in.insert(self.layout.nodes[at].id, id);
            group = self.group_of(at);
        }
    }
}

fn is_free(group: &crate::group::Group) -> bool {
    group.flow == Flow::Free
}

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn navigate(&mut self, direction: Direction) -> Response<M> {
        let Some(current) = self.focused_index() else {
            let order = self.focus_order();
            let showing = order.iter().map(|index| &self.layout.nodes[*index]).filter(|node| node.is_visible());
            let apart = |node: &&Node<M>, from: Point| (node.visible_rect().center() - from).length();
            let first = match self.focus.and(self.focus_place) {
                Some(from) => showing.min_by(|first, second| apart(first, from).total_cmp(&apart(second, from))),
                None => showing.into_iter().next(),
            }
            .map(|node| node.id);
            if first.is_none() {
                return Response::ignored();
            }
            self.set_focus(first);
            return Response::consumed();
        };
        let current = if self.is_shown(current) || self.reading_on {
            current
        } else if self.options.nav_stays_in_view {
            let lost = &self.layout.nodes[current];
            let from = lost.rect.clamp_into(&lost.clip).center();
            let apart = |index: &usize| (self.layout.nodes[*index].visible_rect().center() - from).length();
            let showing = self.focus_order().into_iter().filter(|index| self.layout.nodes[*index].is_visible());
            let nearest = showing.min_by(|first, second| apart(first).total_cmp(&apart(second)));
            if let Some(nearest) = nearest {
                self.set_focus(Some(self.layout.nodes[nearest].id));
            }
            return Response::consumed();
        } else {
            self.scroll_into_view(self.layout.nodes[current].id);
            self.refresh();
            match self.focused_index() {
                Some(current) => current,
                None => return Response::consumed(),
            }
        };
        self.remember_focus();
        if let Some(action) = self.steered(direction) {
            let mut messages = Vec::new();
            self.act(action, &mut messages);
            return Response { messages, consumed: true };
        }
        let axis = direction.axis();
        if let Some(info) = self.layout.nodes[current].track(axis)
            && let Some(step) = scroll_step(&info, direction)
        {
            self.scroll_region(self.track(current, &info), step);
            return Response::consumed();
        }
        let target = self.nav_target(current, direction);
        let reach = |index: usize| {
            axis.of(self.layout.nodes[index].rect.center()) * if direction.forward() { 1.0 } else { -1.0 }
        };
        let wraps = target.is_some_and(|target| reach(target) < reach(current));
        if let Some(region) = self.region_of(current)
            && (wraps || target.is_none_or(|target| !self.layout.is_within(target, region)))
            && let Some(info) = self.layout.nodes[region].track(axis)
            && let Some(step) = scroll_step(&info, direction)
        {
            self.scroll_region(self.track(region, &info), step);
            self.reading_on = true;
            return Response::consumed();
        }
        if let Some(target) = target {
            let id = self.layout.nodes[target].id;
            if let Some(region) = self.region_of(target).filter(|region| !self.layout.is_within(current, *region))
                && let Some(info) = self.layout.nodes[region].track(axis)
            {
                let end = if direction.forward() { 0.0 } else { info.max_offset() };
                self.scroll_region(self.track(region, &info), end - info.offset);
            }
            self.set_focus(Some(id));
        }
        Response::consumed()
    }

    pub fn nav_from(&mut self, from: &str, direction: Direction) -> Option<String> {
        self.refresh();
        let current = self.layout.nodes.iter().position(|node| node.key.as_deref() == Some(from))?;
        let target = self.nav_target(current, direction)?;
        self.layout.nodes[target].key.clone()
    }
}

fn nav_score(direction: Direction, from: &Rect, to: &Rect) -> Option<(f32, bool)> {
    let gap =
        |start: f32, end: f32, other_start: f32, other_end: f32| (other_start - end).max(start - other_end).max(0.0);
    let (from_center, to_center) = (from.center(), to.center());
    let (forward, from_middle, sideways) = match direction {
        Direction::Down if to_center.y > from_center.y + 0.5 => {
            (to.y - from.bottom(), to.y - from_center.y, gap(from.x, from.right(), to.x, to.right()))
        }
        Direction::Up if to_center.y < from_center.y - 0.5 => {
            (from.y - to.bottom(), from_center.y - to.bottom(), gap(from.x, from.right(), to.x, to.right()))
        }
        Direction::Right if to_center.x > from_center.x + 0.5 => {
            (to.x - from.right(), to.x - from_center.x, gap(from.y, from.bottom(), to.y, to.bottom()))
        }
        Direction::Left if to_center.x < from_center.x - 0.5 => {
            (from.x - to.right(), from_center.x - to.right(), gap(from.y, from.bottom(), to.y, to.bottom()))
        }
        _ => return None,
    };
    // A button over a row of squares isn't to the right of the square under it.
    let (across_from, across_to) = match direction {
        Direction::Up | Direction::Down => ((from.x, from.right()), (to.x, to.right())),
        Direction::Left | Direction::Right => ((from.y, from.bottom()), (to.y, to.bottom())),
    };
    let overlapping = across_from.1.min(across_to.1) - across_from.0.max(across_to.0) > 0.5;
    let beside = forward < 0.0 && !overlapping;
    Some((forward.max(0.0) + sideways * 2.0, !beside && sideways <= from_middle.max(0.0)))
}
