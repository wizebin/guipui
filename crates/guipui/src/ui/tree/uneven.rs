//! A list whose rows are as tall as what's in them. Those that haven't been near the view are only guessed at, so where the
//! rest are changes as it's scrolled. What's in view stays where it is, and the offset changes instead.

use std::collections::BTreeMap;

use crate::element::{Element, Kind, Rows};
use crate::geometry::{Axis, Insets};
use crate::id::NodeId;
use crate::ui::tree::sizing::guessed;
use crate::ui::tree::{Area, Geometry, Pass, Tree, base_near, child_id};

/// How far from where it was a row is looked for, once others have come or gone.
const LOOKED_THROUGH: usize = 64;

/// How tall each row is, and how far down each starts, which is quick to ask and to change.
#[derive(Clone, Debug, Default)]
struct Heights {
    each: Vec<f32>,
    /// A Fenwick tree of each with the gap after it.
    sums: Vec<f64>,
    gap: f32,
    guess: f32,
}

impl Heights {
    fn new(each: Vec<f32>, gap: f32, guess: f32) -> Heights {
        let mut sums: Vec<f64> = each.iter().map(|height| f64::from(*height) + f64::from(gap)).collect();
        for place in 1..=sums.len() {
            let above = place + (place & place.wrapping_neg());
            if above <= sums.len() {
                sums[above - 1] += sums[place - 1];
            }
        }
        Heights { each, sums, gap, guess }
    }

    fn start(&self, row: usize) -> f64 {
        let (mut place, mut sum) = (row.min(self.sums.len()), 0.0);
        while place > 0 {
            sum += self.sums[place - 1];
            place &= place - 1;
        }
        sum
    }

    fn total(&self) -> f64 {
        if self.each.is_empty() { 0.0 } else { self.start(self.each.len()) - f64::from(self.gap) }
    }

    fn set(&mut self, row: usize, height: f32) {
        let more = f64::from(height) - f64::from(self.each[row]);
        if more == 0.0 {
            return;
        }
        self.each[row] = height;
        let mut place = row + 1;
        while place <= self.sums.len() {
            self.sums[place - 1] += more;
            place += place & place.wrapping_neg();
        }
    }

    /// The row that's this far down.
    fn at(&self, offset: f64) -> usize {
        let (mut place, mut left) = (0, offset);
        let mut step = self.sums.len().checked_ilog2().map_or(0, |power| 1 << power);
        while step > 0 {
            if place + step <= self.sums.len() && self.sums[place + step - 1] <= left {
                place += step;
                left -= self.sums[place - 1];
            }
            step /= 2;
        }
        place.min(self.sums.len().saturating_sub(1))
    }

    /// The same rows once there are `count`, with those there were `shift` further on.
    fn changed(mut self, count: usize, shift: isize) -> Heights {
        let rows = match shift {
            0.. => {
                let mut rows = vec![self.guess; shift as usize];
                rows.append(&mut self.each);
                rows
            }
            _ => self.each.split_off(shift.unsigned_abs().min(self.each.len())),
        };
        let mut rows = rows;
        rows.resize(count, self.guess);
        Heights::new(rows, self.gap, self.guess)
    }
}

/// How many views' worth of rows are laid out to scroll past them. Any further is only a way to one of the ends.
const FAR: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
struct Still {
    row: usize,
    id: Option<NodeId>,
    /// From the start of the view to the start of the row.
    from: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Uneven {
    heights: Heights,
    still: Still,
    /// The offset it was last given or made.
    offset: f64,
    /// How far to scroll from there, over rows whose heights may only have been guessed.
    asked: Option<f32>,
    /// How much of that was more than there was room for.
    left: f32,
}

impl Uneven {
    pub(super) fn total(&self) -> f64 {
        self.heights.total()
    }

    pub(super) fn span(&self, row: usize) -> Option<(f64, f32)> {
        Some((self.heights.start(row), *self.heights.each.get(row)?))
    }
}

/// The rows made so far, by their places.
struct Making<'a, M> {
    list: usize,
    id: NodeId,
    axis: Axis,
    across: f32,
    build: &'a dyn Fn(usize) -> Element<M>,
    waiting: BTreeMap<usize, Element<M>>,
    known: BTreeMap<usize, usize>,
    made: BTreeMap<usize, usize>,
}

impl<M: Clone + 'static> Tree<M> {
    fn row_height(&mut self, making: &mut Making<M>, heights: &mut Heights, row: usize, pass: Pass) -> f32 {
        if !making.made.contains_key(&row) {
            let child = making.known.get(&row).copied().unwrap_or_else(|| {
                let element = making.waiting.remove(&row).unwrap_or_else(|| (making.build)(row));
                let (row_id, row_scope) =
                    child_id(making.id, &self.at(making.list).scope.rows(making.id), &element, row);
                self.reconcile(Some(making.list), &element, row_id, &row_scope)
            });
            let size = self.measure(child, making.axis.size(f32::INFINITY, making.across), pass);
            heights.set(row, making.axis.main(size));
            making.made.insert(row, child);
        }
        heights.each[row]
    }

    /// Where a row is now, going by its key: where it was, or as much further on as there are more rows, or near those.
    fn row_again(&self, making: &mut Making<M>, still: Still, old_count: usize, count: usize) -> usize {
        let last = count - 1;
        let same = still.row.min(last);
        let Some(id) = still.id else { return same };
        let after = (still.row + count).saturating_sub(old_count).min(last);
        let near =
            (1..=LOOKED_THROUGH).flat_map(|far| [same.checked_sub(far), Some(same + far), after.checked_sub(far)]);
        let places = [Some(same), Some(after)].into_iter().chain(near).flatten().filter(|row| *row <= last);
        let scope = self.at(making.list).scope.rows(making.id);
        for row in places {
            let element = making.waiting.entry(row).or_insert_with(|| (making.build)(row));
            // One without a key is only known by its place.
            if element.key.is_none() {
                return same;
            }
            if child_id(making.id, &scope, element, row).0 == id {
                return row;
            }
        }
        same
    }

    pub(super) fn place_uneven(&mut self, index: usize, area: Area, pass: Pass) {
        let node = self.at(index);
        let Kind::List { axis, count, extent: guess, rows: Rows::Fitted, build } = &node.kind else { return };
        let (axis, count, guess, build) = (*axis, *count, guessed(*guess), build.clone());
        let (id, gap, border) = (node.id, node.style.gap, node.border);
        let asked = node.offset_on(axis, pass.offsets);
        let inner = area.inner;
        let view = axis.main(inner.size());
        let held = self.child_holding(index, pass.keep);

        let node = self.at_mut(index);
        let stale = std::mem::take(&mut node.rows_stale);
        let (was_first, was_last) = std::mem::take(&mut node.rows);
        let was_apart = std::mem::take(&mut node.cells).first().map(|(row, _)| *row);
        let old = std::mem::take(&mut node.children);
        let was: BTreeMap<usize, usize> = (was_first..was_last).chain(was_apart).zip(old.iter().copied()).collect();
        let before = node.uneven.take();
        let id_of = |tree: &Self, row: usize| was.get(&row).map(|child| tree.at(*child).id);

        let fresh = || Uneven {
            heights: Heights::new(vec![guess; count], gap, guess),
            still: Still { row: 0, id: None, from: 0.0 },
            offset: 0.0,
            asked: None,
            left: 0.0,
        };
        let Uneven { mut heights, mut still, offset: was_offset, asked: further, .. } =
            *before.unwrap_or_else(|| Box::new(fresh()));
        if heights.gap != gap || heights.guess != guess {
            heights = Heights::new(std::mem::take(&mut heights.each), gap, guess);
        }
        let told = asked;
        let asked = if further.is_some() { was_offset } else { asked };
        still.from -= further.unwrap_or(0.0);
        // Scrolled to what was thought to be the end is there, however long it turns out to be.
        let mut at_end =
            asked.is_infinite() || (asked != was_offset && asked >= heights.total() - f64::from(view) - 0.5);
        if asked != was_offset && !at_end {
            let row = heights.at(asked);
            still = Still { row, id: id_of(self, row), from: (heights.start(row) - asked) as f32 };
        }

        let outside = self.enter(index);
        let mut making = Making {
            list: index,
            id,
            axis,
            across: axis.cross(inner.size()),
            build: &*build,
            waiting: BTreeMap::new(),
            known: if stale { BTreeMap::new() } else { was.clone() },
            made: BTreeMap::new(),
        };
        self.keep_seen(id, making.known.values().copied());
        let old_count = heights.each.len();
        let mut shift = 0;
        if stale && count > 0 && old_count > 0 {
            let row = self.row_again(&mut making, still, old_count, count);
            shift = row as isize - still.row as isize;
            still.row = row;
        }
        if count != old_count || shift != 0 {
            heights = heights.changed(count, shift);
        }

        let wished = still;
        let (mut first, mut last, mut top) = (0, 0, 0.0);
        if count > 0 {
            (first, top) = (still.row.min(count - 1), still.from);
            loop {
                if at_end {
                    (first, top) = (count, view + gap);
                }
                // Down to the first row in sight.
                while first + 1 < count {
                    let height = self.row_height(&mut making, &mut heights, first, pass);
                    if top + height > 0.0 {
                        break;
                    }
                    (first, top) = (first + 1, top + height + gap);
                }
                while (top > 0.0 || first == count) && first > 0 {
                    first -= 1;
                    top -= self.row_height(&mut making, &mut heights, first, pass) + gap;
                }
                top = top.min(0.0);
                // Those with no height at the very top are past, whichever way it came.
                while first + 1 < count {
                    let below = top + self.row_height(&mut making, &mut heights, first, pass) + gap;
                    if below > 0.0 {
                        break;
                    }
                    (first, top) = (first + 1, below);
                }
                let mut bottom = top;
                last = first;
                while bottom < view && last < count {
                    bottom += self.row_height(&mut making, &mut heights, last, pass) + gap;
                    last += 1;
                }
                let short = last == count && bottom - gap < view && (first > 0 || top < 0.0);
                if at_end || !short {
                    break;
                }
                at_end = true;
            }
        }
        // One more on each side, as in any list.
        let (built_first, built_last) = (first.saturating_sub(1), (last + 1).min(count));
        for row in (built_first..first).chain(last..built_last) {
            self.row_height(&mut making, &mut heights, row, pass);
        }
        let held_row = held.and_then(|child| was.iter().find(|(_, known)| **known == child)).map(|(row, _)| *row);
        let held_row = held_row.and_then(|row| row.checked_add_signed(shift));
        let held_row = held_row.or_else(|| self.recalled_apart(id).map(|(row, _)| row));
        let apart = held_row.filter(|row| *row < count && !(built_first..built_last).contains(row));
        if let Some(row) = apart {
            self.row_height(&mut making, &mut heights, row, pass);
        }
        let offset = heights.start(first) - f64::from(top);
        let base = base_near(offset);
        let content = heights.total().max(f64::from(view));
        let wanted: Vec<usize> = (built_first..built_last).chain(apart).collect();
        // What was made to find its way isn't all in the view.
        let made = std::mem::take(&mut making.made);
        let rows: Vec<usize> = wanted.iter().map(|row| made[row]).collect();
        for child in made.into_values().chain(old) {
            if !rows.contains(&child) && self.slots[child].is_some() {
                self.unmount(child);
            }
        }

        let left = if count > 0 { (heights.start(wished.row) - offset) as f32 - wished.from } else { 0.0 };
        let whole = |row: &usize| {
            let from = (heights.start(*row) - offset) as f32;
            from >= 0.0 && from < view
        };
        // At the very start it stays there, whatever comes to have a height.
        let row = if offset == 0.0 { 0 } else { (first..last).find(whole).unwrap_or(first) };
        let from = (heights.start(row) - offset) as f32;
        let known = wanted.iter().position(|wanted| *wanted == row).map(|place| self.at(rows[place]).id);
        let starts: Vec<f32> = wanted.iter().map(|row| (heights.start(*row) - base) as f32).collect();
        let sizes: Vec<f32> = wanted.iter().map(|row| heights.each[*row]).collect();
        let edge = area.outer.inset(Insets::all(border));
        self.first_row_left(index, was.contains_key(&0), wanted.contains(&0));
        let length = heights.total();
        if self.at(index).assumed_length.is_some_and(|thought| thought != length) {
            self.to_lay_out_again.push(id);
        }
        let node = self.at_mut(index);
        node.scroll = Some(Geometry { axis, viewport: inner, edge, content, base });
        node.children = rows.clone();
        node.rows = (built_first, built_last);
        node.kept_for_focus = apart.is_some();
        node.cells = apart.map(|row| (row, 0)).into_iter().collect();
        node.uneven =
            Some(Box::new(Uneven { heights, still: Still { row, id: known, from }, offset, asked: None, left }));
        if offset != told {
            self.moved.push((id, axis, offset));
        }
        self.flush_orphans();
        for ((start, size), child) in starts.into_iter().zip(sizes).zip(rows) {
            let across = axis.cross(inner.size());
            let rect = axis.rect(axis.start(&inner) + start, axis.other().start(&inner), size, across);
            self.place_at(child, rect, pass);
        }
        self.leave(outside);
        self.check_held(index, pass);
    }

    /// Has a list of uneven rows scroll this much when it's next laid out, whatever is on the way. False for any other.
    pub(crate) fn scroll_uneven(&mut self, id: NodeId, amount: f32, ends: bool) -> bool {
        let Some(index) = self.index.get(&id).copied() else { return false };
        let node = self.at_mut(index);
        let near = node.scroll.is_some_and(|scroll| amount.abs() <= scroll.axis.main(scroll.viewport.size()) * FAR);
        let Some(uneven) = &mut node.uneven else { return false };
        uneven.asked = (near && !ends).then(|| uneven.asked.unwrap_or(0.0) + amount);
        if uneven.asked.is_none() {
            return false;
        }
        self.mark(index, false);
        true
    }

    /// Has a row of a list like this start so far into the view when it's next laid out. False for any other list.
    pub(crate) fn place_row(&mut self, id: NodeId, row: usize, from: f32) -> bool {
        let Some(index) = self.index.get(&id).copied() else { return false };
        let Some(uneven) = &mut self.at_mut(index).uneven else { return false };
        uneven.still = Still { row, id: None, from };
        uneven.asked = Some(0.0);
        self.mark(index, false);
        true
    }

    pub(crate) fn left_over(&self, id: NodeId) -> f32 {
        self.index.get(&id).and_then(|index| self.at(*index).uneven.as_ref()).map_or(0.0, |uneven| uneven.left)
    }

    /// Where what's in view staying still has left the offsets of some lists.
    pub(crate) fn take_moved(&mut self) -> Vec<(NodeId, Axis, f64)> {
        std::mem::take(&mut self.moved)
    }
}

#[cfg(test)]
mod tests {
    use super::Heights;

    #[test]
    fn rows_are_found_by_how_far_down_they_are() {
        let mut heights = Heights::new(vec![10.0, 20.0, 30.0, 40.0, 50.0], 2.0, 10.0);
        let starts = |heights: &Heights| (0..=5).map(|row| heights.start(row)).collect::<Vec<f64>>();
        assert_eq!(starts(&heights), [0.0, 12.0, 34.0, 66.0, 108.0, 160.0]);
        assert_eq!(heights.total(), 158.0);
        assert_eq!([0.0, 11.9, 12.0, 65.0, 66.0, 159.0, 999.0].map(|offset| heights.at(offset)), [0, 0, 1, 2, 3, 4, 4]);
        heights.set(1, 5.0);
        assert_eq!(starts(&heights), [0.0, 12.0, 19.0, 51.0, 93.0, 145.0]);
        let more = heights.clone().changed(8, 2);
        assert_eq!(more.each, [10.0, 10.0, 10.0, 5.0, 30.0, 40.0, 50.0, 10.0]);
        assert_eq!(heights.changed(3, -1).each, [5.0, 30.0, 40.0]);
        let none = Heights::new(Vec::new(), 2.0, 10.0);
        assert_eq!((none.total(), none.at(5.0)), (0.0, 0));
    }
}
