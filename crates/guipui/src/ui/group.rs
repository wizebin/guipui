use std::iter::successors;

use crate::event::PointerKind;
use crate::geometry::{Point, Rect};
use crate::id::NodeId;
use crate::text::rich::HOLE;
use crate::ui::edit::{Marked, View, settle, word_round};
use crate::ui::layout::Content;
use crate::ui::tree::gather::{Gathered, Way};
use crate::ui::{DRAG_SLOP, Press, Track, Ui};

const PULL: f32 = 10.0;
const FASTEST: u32 = 8000;
const FINGER_EDGE: f32 = 32.0;

/// Where a selection begins or ends. What it's in may be a row that's been scrolled away, which `way` still finds.
#[derive(Clone, Debug)]
pub(super) struct End {
    id: Option<NodeId>,
    way: Way,
    byte: usize,
}

impl End {
    fn place(&self) -> (&Way, usize) {
        (&self.way, self.byte)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum By {
    Letter,
    Word,
    Text,
}

/// A selection across the texts of a `selection_group`.
pub(super) struct Together {
    group: NodeId,
    anchor: End,
    caret: End,
    /// What a double or triple press took, which stays selected however it's dragged on.
    picked: [End; 2],
    by: By,
    /// The only one it's in, of a group that has them.
    column: Option<usize>,
}

impl Together {
    fn ends(&self) -> [&End; 2] {
        if self.anchor.place() <= self.caret.place() {
            [&self.anchor, &self.caret]
        } else {
            [&self.caret, &self.anchor]
        }
    }

    fn is_empty(&self) -> bool {
        self.anchor.place() == self.caret.place()
    }
}

impl<M: Clone + 'static> Ui<M> {
    fn selection_around(&self, index: usize) -> Option<usize> {
        let nodes = &self.layout.nodes;
        let above = |at: &usize| nodes[*at].drawn_in();
        successors(Some(index), above).find(|at| nodes[*at].selection_group)
    }

    fn column_in(&self, group: usize, index: usize) -> Option<usize> {
        let nodes = &self.layout.nodes;
        let mut up = successors(Some(index), |at| nodes[*at].parent).take_while(|at| *at != group);
        up.find_map(|at| nodes[at].selection_column)
    }

    fn way_in(&self, group: usize, index: usize) -> Way {
        let nodes = &self.layout.nodes;
        let up = successors(Some(index), |at| nodes[*at].parent).take_while(|at| *at != group);
        let mut way: Way = up.map(|at| nodes[at].place_among).collect();
        way.reverse();
        way
    }

    fn end_at(&self, group: usize, index: usize, byte: usize) -> End {
        End { id: Some(self.layout.nodes[index].id), way: self.way_in(group, index), byte }
    }

    fn together(&self) -> Option<&Together> {
        self.marked.as_ref()?.together.as_deref()
    }

    pub(super) fn is_together(&self) -> bool {
        self.together().is_some()
    }

    pub(super) fn has_marked(&self) -> bool {
        match (self.together(), &self.marked) {
            (Some(together), _) => !together.is_empty(),
            (None, Some(marked)) => marked.spans().iter().any(|span| !span.is_empty()),
            (None, None) => false,
        }
    }

    /// The part of this text that's selected.
    pub(super) fn span_together(&self, index: usize) -> Option<(usize, usize)> {
        let together = self.together()?;
        let node = &self.layout.nodes[index];
        let (Content::Text(content), true) = (&node.content, node.selectable) else { return None };
        let group = self.selection_around(index).filter(|group| self.layout.nodes[*group].id == together.group)?;
        if together.column.is_some() && self.column_in(group, index) != together.column {
            return None;
        }
        let way = self.way_in(group, index);
        let [from, to] = together.ends();
        if way < from.way || way > to.way {
            return None;
        }
        let text = &content.text;
        let start = if way == from.way { settle(text, from.byte) } else { 0 };
        let end = if way == to.way { settle(text, to.byte) } else { text.len() };
        Some((start, end))
    }

    /// Where the selection begins and ends, of those that are laid out.
    pub(super) fn ends_together(&self) -> Option<[Option<(usize, Rect)>; 2]> {
        let together = self.together().filter(|together| !together.is_empty())?;
        let seen = |end: &End| {
            let index = self.layout.index.get(&end.id?).copied()?;
            let view = self.text_view(index)?;
            let (number, along) = view.place(settle(&view.shown.text, end.byte));
            let (line, corner) = (&view.lines[number], self.layout.nodes[index].content_rect());
            Some((index, Rect::new(corner.x + along, corner.y + line.top, 0.0, line.height)))
        };
        Some(together.ends().map(seen))
    }

    fn put_together(&mut self, together: Together) {
        let Together { group, anchor, caret, .. } = &together;
        let id = caret.id.unwrap_or(*group);
        let length = self.layout.get(id).and_then(|node| node.text()).map_or(0, str::len);
        let from = match anchor.way.cmp(&caret.way) {
            std::cmp::Ordering::Equal => anchor.byte.min(length),
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Greater => length,
        };
        let mut marked = Marked::new(id, from, caret.byte.min(length));
        marked.together = Some(Box::new(together));
        self.whole_words = false;
        self.marked = Some(marked);
        self.undrawn = true;
    }

    /// Selects part of one text of a group, if it's in one.
    pub(super) fn mark_in_group(&mut self, id: NodeId, anchor: usize, caret: usize, by_word: bool) -> bool {
        let Some(index) = self.layout.index.get(&id).copied() else { return false };
        let Some(group) = self.selection_around(index).filter(|_| self.layout.nodes[index].selectable) else {
            return false;
        };
        let (anchor, caret) = (self.end_at(group, index, anchor), self.end_at(group, index, caret));
        let by = if by_word { By::Word } else { By::Letter };
        let picked = [anchor.clone(), caret.clone()];
        let column = self.column_in(group, index);
        self.put_together(Together { group: self.layout.nodes[group].id, anchor, caret, picked, by, column });
        true
    }

    pub(super) fn mark_group(&mut self, index: usize) -> bool {
        let Some(group) = self.selection_around(index) else { return false };
        let group = self.layout.nodes[group].id;
        let column = self.together().filter(|together| together.group == group).and_then(|together| together.column);
        let from = End { id: None, way: Way::new(), byte: 0 };
        let to = End { id: None, way: vec![(usize::MAX, 0)], byte: usize::MAX };
        self.put_together(Together {
            group,
            anchor: from.clone(),
            caret: to.clone(),
            picked: [from, to],
            by: By::Text,
            column,
        });
        true
    }

    pub(super) fn mark_all_together(&mut self) {
        let group = self.together().and_then(|together| self.layout.index.get(&together.group).copied());
        if let Some(group) = group {
            self.mark_group(group);
        }
    }

    /// Takes hold of the other end by the one that isn't held.
    pub(super) fn hold_end(&mut self, first: bool) {
        let Some(together) = self.marked.as_mut().and_then(|marked| marked.together.take()) else { return };
        let [from, to] = together.ends().map(End::clone);
        let (anchor, caret) = if first { (to, from) } else { (from, to) };
        let picked = [anchor.clone(), anchor.clone()];
        self.put_together(Together { anchor, caret, picked, by: By::Letter, ..*together });
    }

    /// The text of a group nearest to somewhere, and where in it that is. On the same line comes before nearer by.
    fn nearest_in(&self, group: usize, column: Option<usize>, position: Point) -> Option<(usize, usize, View)> {
        let apart = |at: f32, start: f32, end: f32| (start - at).max(at - end).max(0.0);
        let moved = self.moved();
        let own = |index: usize| {
            let inverse = moved.as_ref().and_then(|moved| moved[index].inverse());
            inverse.and_then(|inverse| inverse.apply(position)).unwrap_or(position)
        };
        // By the measure of what they're all in, as each may have its own.
        let (inverse, at) = (moved.as_ref().and_then(|moved| moved[group].inverse()), own(group));
        let away = |index: usize| {
            let rect = self.layout.nodes[index].visible_rect();
            let within = moved.as_ref().zip(inverse).and_then(|(moved, back)| moved[index].then(back).bounds(&rect));
            let (rect, position) = (within.unwrap_or(rect), at);
            (apart(position.y, rect.y, rect.bottom()), apart(position.x, rect.x, rect.right()))
        };
        let nodes = &self.layout.nodes;
        let shown = (group..nodes.len()).filter(|index| nodes[*index].selectable && nodes[*index].is_visible());
        let ours = shown.filter(|index| {
            self.selection_around(*index) == Some(group)
                && (column.is_none() || self.column_in(group, *index) == column)
        });
        let nearest = ours
            .map(|index| (away(index), index))
            .min_by(|(first, _), (second, _)| first.0.total_cmp(&second.0).then(first.1.total_cmp(&second.1)));
        let (_, index) = nearest?;
        let view = self.text_view(index)?;
        let rect = nodes[index].content_rect();
        let under = match own(index).y {
            above if above < rect.y => 0,
            below if below > rect.bottom() => view.shown.text.len(),
            _ => self.mark_under(index, &view, position),
        };
        Some((index, under, view))
    }

    /// The group a press selects in: of a text, or of a gap between them that has nothing else to press.
    fn group_pressed(&self, index: usize) -> Option<usize> {
        let nodes = &self.layout.nodes;
        if nodes[index].selectable {
            return self.selection_around(index);
        }
        let group = self.selection_around(index)?;
        let mut inside = successors(Some(index), |at| nodes[*at].parent).take_while(|at| *at != group);
        (!inside.any(|at| nodes[at].takes_press())).then_some(group)
    }

    pub(super) fn press_together(&mut self, index: usize, position: Point) -> bool {
        let Some(group) = self.group_pressed(index) else { return false };
        let Some((index, under, view)) = self.nearest_in(group, None, position) else { return false };
        let count = self.count_click(position);
        self.picked = None;
        let id = self.layout.nodes[group].id;
        let held = self.marked.take().and_then(|marked| marked.together).filter(|held| held.group == id);
        if let Some(held) = held.filter(|_| self.modifiers.shift && count == 1) {
            let near = held.column.and_then(|_| self.nearest_in(group, held.column, position));
            let (index, under) = near.map_or((index, under), |(index, under, _)| (index, under));
            let caret = self.end_at(group, index, under);
            let picked = [held.anchor.clone(), held.anchor.clone()];
            self.put_together(Together { caret, picked, by: By::Letter, ..*held });
            return true;
        }
        let text = &view.shown.text;
        let (by, (start, end)) = match count {
            1 => (By::Letter, (under, under)),
            2 => (By::Word, word_round(text, under)),
            _ => (By::Text, (0, text.len())),
        };
        let (anchor, caret) = (self.end_at(group, index, start), self.end_at(group, index, end));
        let column = self.column_in(group, index);
        self.put_together(Together { group: id, picked: [anchor.clone(), caret.clone()], anchor, caret, by, column });
        true
    }

    pub(super) fn drag_together(&mut self, position: Point) {
        let Some(together) = self.together() else { return };
        let Some(group) = self.layout.index.get(&together.group).copied() else { return };
        let Some((index, under, view)) = self.nearest_in(group, together.column, position) else { return };
        let text = &view.shown.text;
        let [first, last] = &together.picked;
        let here = self.end_at(group, index, under);
        let (start, end) = match together.by {
            By::Letter => (under, under),
            By::Word => word_round(text, under),
            By::Text => (0, text.len()),
        };
        let (anchor, caret) = if here.place() < first.place() {
            (last.clone(), End { byte: start, ..here })
        } else if here.place() > last.place() {
            (first.clone(), End { byte: end, ..here })
        } else {
            (first.clone(), last.clone())
        };
        let same = |one: &End, other: &End| one.place() == other.place();
        if same(&anchor, &together.anchor) && same(&caret, &together.caret) {
            return;
        }
        let (group, picked, by, column) = (together.group, together.picked.clone(), together.by, together.column);
        self.put_together(Together { group, anchor, caret, picked, by, column });
    }

    pub(super) fn drags_together(&self, press: &Press) -> bool {
        let field = press.target.and_then(|id| self.layout.get(id));
        press.selecting && self.is_together() && !field.is_some_and(|node| matches!(node.content, Content::Input(_)))
    }

    /// How fast to scroll for something held this far past where it starts to. It gathers speed, or the far end of a long
    /// list would take minutes.
    pub(super) fn pull(&self, past: f32) -> f32 {
        let most = self.options.fastest_pull.unwrap_or(FASTEST) as f32;
        (past * PULL * (1.0 + self.pulling * self.pulling)).clamp(-most, most)
    }

    pub(super) fn keep_pulling(&mut self, pulls: &[(Track, f32)], seconds: f32) {
        let goes_on = pulls.iter().any(|(track, _)| self.pulled.contains(track));
        self.pulling = if goes_on { self.pulling + seconds } else { 0.0 };
        self.pulled = pulls.iter().map(|(track, _)| *track).collect();
    }

    /// The regions that scroll as a selection, of text or of cells, is held past their edges, and how fast.
    pub(super) fn pulled(&self) -> Option<(Point, Vec<(Track, f32)>)> {
        let press = self.presses.iter().find(|press| press.celled.is_some() || self.drags_together(press))?;
        let edge = if press.kind == PointerKind::Touch { FINGER_EDGE } else { 0.0 };
        if (press.last - press.start).length() < DRAG_SLOP {
            return Some((press.last, Vec::new()));
        }
        let index = match press.celled {
            Some(celled) => self.layout.index.get(&celled.holder).copied()?,
            None => {
                let together = self.together()?;
                let group = self.layout.index.get(&together.group).copied()?;
                self.nearest_in(group, together.column, press.last)?.0
            }
        };
        let pull = |(region, info): (usize, crate::ui::layout::ScrollInfo)| {
            if press.celled.is_some_and(|celled| region == index && celled.stays_put(info.axis)) {
                return None;
            }
            let at = info.axis.of(self.own_point(region, press.last));
            let (start, end) = (info.axis.start(&info.viewport) + edge, info.axis.end(&info.viewport) - edge);
            let past = (at - end).max(0.0) - (start - at).max(0.0);
            let room = if past > 0.0 { info.max_offset() - info.offset } else { info.offset };
            let speed = self.pull(past);
            (past != 0.0 && room > 0.5).then(|| (self.track(region, &info), speed))
        };
        Some((press.last, self.scroll_chain(index).into_iter().filter_map(pull).collect()))
    }

    pub(super) fn pull_held(&mut self, seconds: f32, messages: &mut Vec<M>) {
        let Some((position, pulled)) = self.pulled() else { return };
        self.keep_pulling(&pulled, seconds);
        for (track, speed) in pulled {
            self.scroll_region(track, f64::from(speed * seconds));
        }
        self.refresh();
        match self.presses.iter().position(|press| press.celled.is_some()) {
            Some(place) => self.drag_cells(place, position, messages),
            None => self.drag_together(position),
        }
    }

    pub(super) fn text_together(&mut self) -> Option<String> {
        let marked = self.marked.as_ref()?;
        let together = marked.together.as_deref()?;
        let [from, to] = together.ends();
        let mut gathered = Gathered::new(from.place(), to.place(), together.column);
        if !together.is_empty() {
            self.tree.gather(together.group, &mut gathered);
        }
        Some(gathered.text.replace(HOLE, ""))
    }

    /// Things may have been put in before what's selected, or the group may have gone.
    pub(super) fn follow_together(&mut self) {
        let Some(together) = self.marked.as_mut().and_then(|marked| marked.together.as_mut()) else { return };
        if !self.layout.get(together.group).is_some_and(|node| node.selection_group) {
            self.marked = None;
            return;
        }
        let Together { group, anchor, caret, picked: [first, last], .. } = &mut **together;
        for end in [anchor, caret, first, last] {
            if let Some(way) = end.id.and_then(|id| self.tree.way_to(*group, id)) {
                end.way = way;
            }
        }
    }
}
