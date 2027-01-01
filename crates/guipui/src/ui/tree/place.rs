use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::element::{Kind, Rows};
use crate::geometry::{Axis, Insets, Point, Rect, Size};
use crate::style::{Align, Anchor, Length, Style};
use crate::text::rich::HOLE;
use crate::tracks::Tracks;
use crate::ui::layout::Content;
use crate::ui::tree::compare::holds_children;
use crate::ui::tree::sizing::{
    align_on, bounds_on, clamp_on, content_inset, length_on, list_length, margin_total, margins_on, pitch, resolve,
    tiles_across, with_aspect,
};
use crate::ui::tree::{Area, Flowed, Geometry, OVERSCAN, Pass, Tree, base_near, child_id};

impl<M: Clone + 'static> Tree<M> {
    pub(super) fn place_at(&mut self, child: usize, rect: Rect, pass: Pass) {
        let node = self.at_mut(child);
        node.offset = Point::new(rect.x, rect.y);
        node.pinned = (false, false);
        self.place(child, rect.size(), pass);
    }

    pub(super) fn place(&mut self, index: usize, size: Size, pass: Pass) {
        let node = self.at_mut(index);
        if node.placed && !node.dirty && node.size == size {
            return;
        }
        node.size = size;
        node.placed = true;
        node.dirty = false;
        let (style, border) = (node.style, node.border);
        let outer = Rect::new(0.0, 0.0, size.width, size.height);
        let inner = outer.inset(content_inset(&style, border));
        let area = Area { outer, inner };
        match &node.kind {
            Kind::Line { axis } => {
                let axis = *axis;
                self.place_line(index, axis, area, pass);
            }
            Kind::Scroll { axis } => {
                let axis = *axis;
                let unbounded = axis.size(f32::INFINITY, axis.cross(inner.size()));
                let content = self.line_content(index, axis, unbounded, style.gap, pass);
                let content_main = axis.main(content).max(axis.main(inner.size()));
                let edge = outer.inset(Insets::all(border));
                self.at_mut(index).scroll =
                    Some(Geometry { axis, viewport: inner, edge, content: f64::from(content_main), base: 0.0 });
                let content_rect =
                    axis.rect(axis.start(&inner), axis.other().start(&inner), content_main, axis.cross(inner.size()));
                self.place_line(index, axis, Area { inner: content_rect, ..area }, pass);
            }
            Kind::Wrap { axis } => {
                let axis = *axis;
                self.place_wrap(index, axis, area, pass);
            }
            Kind::Tiles { min } => {
                let min = *min;
                let (wide, rows) = self.tile_rows(index, min, area.inner.width, style.gap, pass);
                let mut top = area.inner.y;
                for (tall, row) in rows {
                    for (place, child) in row.into_iter().enumerate() {
                        let left = area.inner.x + place as f32 * (wide + style.gap);
                        self.place_at(child, Rect::new(left, top, wide, tall), pass);
                    }
                    top += tall + style.gap;
                }
                self.place_absolute(index, area, pass);
            }
            Kind::Stack => {
                for child in self.at(index).children.clone() {
                    if self.in_flow(child) {
                        self.place_overlaid(child, area.inner, style.align, pass);
                    }
                }
                self.place_absolute(index, area, pass);
            }
            Kind::List { rows: Rows::Fitted, .. } => self.place_uneven(index, area, pass),
            Kind::List { .. } => self.place_list(index, area, pass),
            Kind::Grid { .. } => self.place_grid(index, area, pass),
            Kind::Text(_) if !node.children.is_empty() => self.place_in_words(index, area, pass),
            Kind::Text(_) | Kind::Part(_) | Kind::Input(_) | Kind::Image(_) | Kind::Strokes(_) | Kind::Hole => {}
            Kind::Component(_) => unreachable!("components are rendered before they're mounted"),
        }
        self.place_floats(index, pass);
    }

    fn place_in_words(&mut self, index: usize, area: Area, pass: Pass) {
        let (corner, width) = (Point::new(area.inner.x, area.inner.y), area.inner.width);
        let content = self.with_rooms(index, width, pass);
        let lines = pass.measure.lines(&content, width);
        let among = self.among_words(index);
        let rooms: Vec<usize> = content.spans.iter().flat_map(|spans| spans.rooms()).collect();
        for (child, at) in among.into_iter().zip(rooms) {
            if !self.in_flow(child) {
                continue;
            }
            let found = lines.iter().find_map(|line| {
                let letter = line.letters.iter().find(|letter| letter.part == (at..at + HOLE.len_utf8()))?;
                Some((line, letter))
            });
            // It can be in what was cut to make the text fit.
            let Some((line, letter)) = found else {
                self.at_mut(child).placed = false;
                continue;
            };
            let style = self.at(child).style;
            let size = self.measure(child, Size::new(width, f32::INFINITY), pass);
            let (before, _) = margins_on(&style, Axis::Horizontal);
            let (above, below) = margins_on(&style, Axis::Vertical);
            let top = line.top + (line.height - size.height - above - below) * 0.5 + above;
            let (left, top) = (corner.x + letter.left + before, pass.whole(corner.y + top));
            self.place_at(child, Rect::new(left, top, size.width, size.height), pass);
        }
        for child in self.at(index).children.clone() {
            let Kind::Part(part) = &self.at(child).kind else { continue };
            let part = part.clone();
            let pieces: Vec<Rect> = lines
                .iter()
                .flat_map(|line| {
                    let stretches = line.stretches(part.start, part.end).into_iter();
                    stretches.map(|(left, width)| Rect::new(corner.x + left, corner.y + line.top, width, line.height))
                })
                .collect();
            let Some(around) = pieces.iter().copied().reduce(|one, other| one.around(&other)) else {
                self.at_mut(child).placed = false;
                continue;
            };
            let node = self.at_mut(child);
            node.pieces = pieces;
            self.place_at(child, around, pass);
        }
        let node = self.at_mut(index);
        Arc::make_mut(&mut node.props).content = Content::Text(content);
        self.place_absolute(index, area, pass);
    }

    fn place_floats(&mut self, index: usize, pass: Pass) {
        let node = self.at(index);
        if !holds_children(&node.kind) || node.children.iter().all(|child| !self.at(*child).is_apart()) {
            return;
        }
        for child in node.children.clone() {
            if !self.at(child).is_apart() || !self.is_present(child) {
                continue;
            }
            match self.at(child).props.panel.as_ref().map(|mounted| (mounted.on.room(), mounted.on.scale())) {
                Some((room, scale)) => {
                    self.place_at(child, room, Pass { screen: room.size(), snap: Some(scale), ..pass });
                }
                None => self.place_float(child, pass),
            }
        }
    }

    pub(super) fn place_float(&mut self, index: usize, pass: Pass) {
        let covers = self.at(index).style.float.is_some_and(|float| float.anchor == Anchor::Screen);
        let wanted = if covers { pass.screen } else { self.measure(index, pass.screen, pass) };
        let size = Size::new(wanted.width.min(pass.screen.width), wanted.height.min(pass.screen.height));
        self.place_at(index, Rect::new(0.0, 0.0, size.width, size.height), pass);
    }

    fn place_overlaid(&mut self, child: usize, within: Rect, default_align: Align, pass: Pass) {
        let style = self.at(child).style;
        let space = within.inset(style.margin);
        let measured = self.measure(child, space.size(), pass);
        let align_of = |axis: Axis| align_on(&style, axis).unwrap_or(default_align);
        let size_on = |axis: Axis| {
            let room = axis.main(space.size());
            let parent = axis.main(within.size());
            let size = match length_on(&style, axis) {
                Length::Px(pixels) => Some(pixels),
                Length::Parent(fraction) => Some(parent * fraction),
                Length::Screen(fraction) => Some(axis.main(pass.screen) * fraction),
                Length::Fill(_) => Some(room),
                Length::Fit if style.aspect.is_some() => None,
                Length::Fit if align_of(axis) == Align::Stretch => Some(room),
                Length::Fit => Some(axis.main(measured)),
            };
            size.map(|size| clamp_on(&style, axis, size, parent, pass.screen))
        };
        let (width, height) = with_aspect(&style, size_on(Axis::Horizontal), size_on(Axis::Vertical));
        let (width, height) = (width.unwrap_or(measured.width), height.unwrap_or(measured.height));
        let position =
            |axis: Axis, size: f32| axis.start(&space) + pass.aligned(align_of(axis), axis.main(space.size()), size);
        let (x, y) = (position(Axis::Horizontal, width), position(Axis::Vertical, height));
        self.place_at(child, Rect::new(x, y, width, height), pass);
    }

    fn place_absolute(&mut self, index: usize, area: Area, pass: Pass) {
        for child in self.at(index).children.clone() {
            let node = self.at(child);
            if node.style.absolute && !node.is_apart() && self.is_present(child) {
                self.place_overlaid(child, area.outer, Align::Start, pass);
                self.at_mut(child).pinned = (true, true);
            }
        }
    }

    pub(super) fn line_mains(
        &mut self,
        flow: &[Flowed],
        axis: Axis,
        gap: f32,
        space: Size,
        pass: Pass,
    ) -> (Vec<f32>, f32) {
        let count = flow.len();
        let gaps = gap * count.saturating_sub(1) as f32;
        let main_space = axis.main(space);
        let cross_space = axis.cross(space);
        let cross_axis = axis.other();
        let weight = |style: &Style| match length_on(style, axis) {
            _ if style.expand > 0.0 => style.expand,
            Length::Fill(weight) => weight,
            _ => 0.0,
        };

        let mut used = gaps;
        let mut weights = 0.0;
        let mut mains: Vec<Option<f32>> = Vec::with_capacity(count);
        for Flowed { child, style, .. } in flow {
            used += margin_total(style, axis);
            if weight(style) > 0.0 {
                weights += weight(style);
                mains.push(None);
                continue;
            }
            let natural = match resolve(length_on(style, axis), main_space, axis.main(pass.screen)) {
                Some(pixels) => pixels,
                None => {
                    let available = axis.size(main_space, cross_space - margin_total(style, cross_axis));
                    axis.main(self.measure(*child, available, pass))
                }
            };
            let main = clamp_on(style, axis, natural, main_space, pass.screen);
            used += main;
            mains.push(Some(main));
        }

        if used - main_space > 0.01 {
            used -= self.shrink(flow, &mut mains, axis, main_space, cross_space, used - main_space, pass);
        }
        let leftover = (main_space - used).max(0.0);
        let limited = |style: &Style, share: f32| clamp_on(style, axis, share, main_space, pass.screen);
        let shares: Vec<usize> = (0..count).filter(|place| mains[*place].is_none()).collect();
        let weight_at = |place: &usize| weight(&flow[*place].style);
        let limit_at = |place: usize, share: f32| limited(&flow[place].style, share);
        for (place, share) in shares.iter().zip(shared_out(leftover, &shares, weight_at, limit_at)) {
            mains[*place] = Some(share);
        }
        (mains.into_iter().map(Option::unwrap_or_default).collect(), weights)
    }

    fn place_line(&mut self, index: usize, axis: Axis, area: Area, pass: Pass) {
        let style = self.at(index).style;
        let inner = area.inner;
        let flow = self.flow(index);
        let count = flow.len();
        let gaps = style.gap * count.saturating_sub(1) as f32;
        let main_space = axis.main(inner.size());
        let cross_space = axis.cross(inner.size());
        let cross_axis = axis.other();
        let (mains, weights) = self.line_mains(&flow, axis, style.gap, inner.size(), pass);

        let margins: f32 = flow.iter().map(|Flowed { style, .. }| margin_total(style, axis)).sum();
        let free = (main_space - gaps - margins - mains.iter().sum::<f32>()).max(0.0);
        let (mut cursor, spacing) =
            if weights > 0.0 { (0.0, style.gap) } else { pass.justified(style.justify, free, style.gap, count) };

        for (Flowed { child, style: child_style, .. }, main) in flow.iter().zip(mains) {
            let (main_before, main_after) = margins_on(child_style, axis);
            let (cross_before, _) = margins_on(child_style, cross_axis);
            let room = cross_space - margin_total(child_style, cross_axis);
            let align = align_on(child_style, cross_axis).unwrap_or(style.align);
            let cross = match (length_on(child_style, cross_axis), child_style.aspect) {
                (Length::Px(pixels), _) => pixels,
                (Length::Parent(fraction), _) => cross_space * fraction,
                (Length::Screen(fraction), _) => cross_axis.main(pass.screen) * fraction,
                (Length::Fill(_), _) => room,
                (Length::Fit, Some(ratio)) => match axis {
                    Axis::Horizontal => main / ratio,
                    Axis::Vertical => main * ratio,
                },
                (Length::Fit, None) if align == Align::Stretch => room,
                (Length::Fit, None) => self.across(*child, axis, main, room, pass),
            };
            let cross = clamp_on(child_style, cross_axis, cross, cross_space, pass.screen);
            let rect = axis.rect(
                axis.start(&inner) + cursor + main_before,
                cross_axis.start(&inner) + cross_before + pass.aligned(align, room, cross),
                main,
                cross,
            );
            self.place_at(*child, rect, pass);
            cursor += main_before + main + main_after + spacing;
        }
        self.place_absolute(index, area, pass);
    }

    #[expect(clippy::too_many_arguments, reason = "each is something of its own")]
    fn shrink(
        &mut self,
        flow: &[Flowed],
        mains: &mut [Option<f32>],
        axis: Axis,
        main_space: f32,
        cross_space: f32,
        overflow: f32,
        pass: Pass,
    ) -> f32 {
        let mut floors = Vec::with_capacity(flow.len());
        for (Flowed { child, style, scrolls }, main) in flow.iter().zip(mains.iter()) {
            let floor = match main {
                None => 0.0,
                Some(main) if style.shrink <= 0.0 => *main,
                Some(main) => match bounds_on(style, axis).0 {
                    Some(min) => resolve(min, main_space, axis.main(pass.screen)).unwrap_or(0.0).min(*main),
                    None if *scrolls => 0.0,
                    // As CSS's automatic minimum.
                    None => self.narrowest(*child, axis, cross_space, pass).min(*main),
                },
            };
            floors.push(floor);
        }
        let mut remaining = overflow;
        for _ in 0..4 {
            let weight: f32 = mains
                .iter()
                .zip(flow)
                .zip(&floors)
                .filter_map(|((main, Flowed { style, .. }), floor)| {
                    main.filter(|main| main > floor).map(|main| main * style.shrink)
                })
                .sum();
            if weight <= 0.0 || remaining <= 0.01 {
                break;
            }
            let round = remaining;
            for ((main, Flowed { style, .. }), floor) in mains.iter_mut().zip(flow).zip(&floors) {
                let Some(size) = main else { continue };
                if *size <= *floor {
                    continue;
                }
                let cut = (round * *size * style.shrink / weight).min(*size - floor);
                *size -= cut;
                remaining -= cut;
            }
        }
        overflow - remaining
    }

    fn place_wrap(&mut self, index: usize, axis: Axis, area: Area, pass: Pass) {
        let style = self.at(index).style;
        let cross_axis = axis.other();
        let lines = self.wrap_lines(index, axis, area.inner.size(), style.gap, pass);
        let mut cross_cursor = cross_axis.start(&area.inner);
        for line in lines {
            let free = (axis.main(area.inner.size()) - line.main).max(0.0);
            let (start, spacing) = pass.justified(style.justify, free, style.gap, line.items.len());
            let mut cursor = axis.start(&area.inner) + start;
            for (child, size) in line.items {
                let child_style = self.at(child).style;
                let (main_before, main_after) = margins_on(&child_style, axis);
                let (cross_before, _) = margins_on(&child_style, cross_axis);
                let room = line.cross - margin_total(&child_style, cross_axis);
                let align = align_on(&child_style, cross_axis).unwrap_or(style.align);
                let cross = match (length_on(&child_style, cross_axis), align) {
                    (Length::Fit, Align::Stretch) | (Length::Fill(_), _) => room,
                    _ => axis.cross(size),
                };
                let main = axis.main(size);
                let rect = axis.rect(
                    cursor + main_before,
                    cross_cursor + cross_before + pass.aligned(align, room, cross),
                    main,
                    cross,
                );
                self.place_at(child, rect, pass);
                cursor += main_before + main + main_after + spacing;
            }
            cross_cursor += line.cross + style.gap;
        }
        self.place_absolute(index, area, pass);
    }

    /// What had the focus may not be in the row any more, now that it has been made again.
    pub(super) fn check_held(&mut self, index: usize, pass: Pass) {
        if self.at(index).kept_for_focus && self.child_holding(index, pass.keep).is_none() {
            self.to_lay_out_again.push(self.at(index).id);
        }
    }

    /// Once it's gone it's made again to be measured, without the state it had.
    pub(super) fn first_row_left(&mut self, index: usize, had: bool, has: bool) {
        let node = self.at(index);
        if had && !has && node.by_first {
            self.to_lay_out_again.push(node.id);
        }
    }

    fn place_list(&mut self, index: usize, area: Area, pass: Pass) {
        let node = self.at(index);
        let Kind::List { axis, count, extent, rows, build } = &node.kind else { return };
        let (axis, count, extent, layout, build) = (*axis, *count, *extent, *rows, build.clone());
        let (id, gap, border) = (node.id, node.style.gap, node.border);
        let inner = area.inner;
        let viewport_main = f64::from(axis.main(inner.size()));
        let pitch = pitch(extent, gap);
        let viewport_cross = axis.cross(inner.size());
        let across = match layout {
            Rows::Tiled { min } => tiles_across(viewport_cross, min, gap),
            _ => 1,
        };
        let wide = (viewport_cross - (across - 1) as f32 * gap) / across as f32;
        let content_main = list_length(count.div_ceil(across), extent, gap).max(viewport_main);
        let offset = node.offset_on(axis, pass.offsets).clamp(0.0, content_main - viewport_main);
        let edge = area.outer.inset(Insets::all(border));
        let (first, last) = if extent <= 0.0 || pitch <= 0.0 || count == 0 {
            (0, 0)
        } else {
            let first = ((offset / pitch).floor() as usize).saturating_sub(OVERSCAN);
            let last = ((offset + viewport_main) / pitch).ceil() as usize + OVERSCAN;
            ((first * across).min(count), (last * across).min(count))
        };
        let base = base_near(offset);
        let held = self.child_holding(index, pass.keep);
        let node = self.at_mut(index);
        node.scroll = Some(Geometry { axis, viewport: inner, edge, content: content_main, base });
        let stale = std::mem::take(&mut node.rows_stale);
        let (was_first, was_last) = std::mem::replace(&mut node.rows, (first, last));
        let old = std::mem::take(&mut node.children);
        let was_apart = std::mem::take(&mut node.cells).first().map(|(row, _)| *row);
        let place_of = |row_index: usize| match was_apart {
            Some(apart) if apart == row_index => Some(was_last - was_first),
            _ => (row_index >= was_first && row_index < was_last).then(|| row_index - was_first),
        };
        let held_row = held
            .and_then(|child| old.iter().position(|known| *known == child))
            .map(|place| if place < was_last - was_first { was_first + place } else { was_apart.unwrap_or(0) })
            .or_else(|| self.recalled_apart(id).map(|(row, _)| row));
        let apart = held_row.filter(|row_index| *row_index < count && !(first..last).contains(row_index));
        let wanted: Vec<usize> = (first..last).chain(apart).collect();
        let outside = self.enter(index);
        let mut rows = Vec::with_capacity(wanted.len());
        let scope = self.at(index).scope.rows(id);
        let kept = |row_index: usize| place_of(row_index).filter(|_| !stale).and_then(|place| old.get(place).copied());
        self.keep_seen(id, wanted.iter().copied().filter_map(kept));
        for row_index in wanted.iter().copied() {
            rows.push(kept(row_index).unwrap_or_else(|| {
                let row = build(row_index);
                let (row_id, row_scope) = child_id(id, &scope, &row, row_index);
                self.reconcile(Some(index), &row, row_id, &row_scope)
            }));
        }
        for child in old {
            if !rows.contains(&child) {
                self.unmount(child);
            }
        }
        self.first_row_left(index, was_first == 0 && was_last > 0 || was_apart == Some(0), wanted.contains(&0));
        let node = self.at_mut(index);
        node.children = rows.clone();
        node.kept_for_focus = apart.is_some();
        node.cells = apart.map(|row_index| (row_index, 0)).into_iter().collect();
        self.flush_orphans();
        for (row_index, child) in wanted.into_iter().zip(rows) {
            let start = axis.start(&inner) + ((row_index / across) as f64 * pitch - base) as f32;
            let beside = axis.other().start(&inner) + (row_index % across) as f32 * (wide + gap);
            let rect = axis.rect(start, beside, extent, wide);
            self.place_at(child, rect, pass);
        }
        self.leave(outside);
        self.check_held(index, pass);
    }

    fn place_grid(&mut self, index: usize, area: Area, pass: Pass) {
        let node = self.at(index);
        let Kind::Grid { rows, columns, pinned_rows, pinned_columns, build, .. } = &node.kind else { return };
        let (rows, columns, build) = (rows.clone(), columns.clone(), build.clone());
        let pinned_rows = (*pinned_rows).min(rows.count());
        let pinned_columns = (*pinned_columns).min(columns.count());
        let id = node.id;
        let inner = area.inner;
        let (pinned_width, pinned_height) = (columns.start(pinned_columns) as f32, rows.start(pinned_rows) as f32);
        let body = Rect::new(
            inner.x + pinned_width,
            inner.y + pinned_height,
            (inner.width - pinned_width).max(0.0),
            (inner.height - pinned_height).max(0.0),
        );
        let track = |axis: Axis, tracks: &Tracks, pinned: f32| {
            let (viewport, pinned) = (f64::from(axis.main(body.size())), f64::from(pinned));
            let content = (tracks.total() - pinned).max(viewport);
            let sticks = if node.props.sticks && axis == Axis::Vertical { f64::INFINITY } else { 0.0 };
            let offset = (pass.offsets)(id, axis).unwrap_or(sticks).clamp(0.0, content - viewport);
            let first = tracks.at(pinned + offset).saturating_sub(OVERSCAN);
            let last = (tracks.at(pinned + offset + viewport) + 1 + OVERSCAN).min(tracks.count());
            (Geometry { axis, viewport: body, edge: inner, content, base: base_near(offset) }, first, last)
        };
        let (down, first_row, last_row) = track(Axis::Vertical, &rows, pinned_height);
        let (sideways, first_column, last_column) = track(Axis::Horizontal, &columns, pinned_width);
        let shown_rows = (0..pinned_rows).chain(first_row.max(pinned_rows)..last_row);
        let shown_columns: Vec<usize> =
            (0..pinned_columns).chain(first_column.max(pinned_columns)..last_column).collect();
        let layer = |row: usize, column: usize| (row < pinned_rows) as u8 * 2 + (column < pinned_columns) as u8;
        let mut wanted: Vec<(usize, usize)> =
            shown_rows.flat_map(|row| shown_columns.iter().map(move |column| (row, *column))).collect();
        wanted.sort_by_key(|(row, column)| layer(*row, *column));

        let held = self.child_holding(index, pass.keep);
        let node = self.at_mut(index);
        node.scroll = Some(down);
        node.across = Some(sideways);
        let stale = std::mem::take(&mut node.rows_stale);
        node.kept_for_focus = false;
        let old_cells = std::mem::take(&mut node.cells);
        let old = std::mem::take(&mut node.children);
        let held_cell =
            held.and_then(|child| old.iter().position(|known| *known == child)).map(|place| old_cells[place]);
        let held_cell = held_cell.or_else(|| self.recalled_apart(id));
        if let Some(cell) =
            held_cell.filter(|cell| cell.0 < rows.count() && cell.1 < columns.count() && !wanted.contains(cell))
        {
            wanted.push(cell);
            self.at_mut(index).kept_for_focus = true;
        }
        let built: HashMap<(usize, usize), usize> =
            if stale { Default::default() } else { old_cells.into_iter().zip(old.iter().copied()).collect() };
        let outside = self.enter(index);
        let mut children = Vec::with_capacity(wanted.len());
        let scope = self.at(index).scope.rows(id);
        self.keep_seen(id, wanted.iter().filter_map(|cell| built.get(cell).copied()));
        for (row, column) in &wanted {
            children.push(built.get(&(*row, *column)).copied().unwrap_or_else(|| {
                let cell = build(*row, *column);
                let (cell_id, cell_scope) = child_id(id, &scope, &cell, row * columns.count() + column);
                self.reconcile(Some(index), &cell, cell_id, &cell_scope)
            }));
        }
        let kept: HashSet<usize> = children.iter().copied().collect();
        for child in old {
            if !kept.contains(&child) {
                self.unmount(child);
            }
        }
        let node = self.at_mut(index);
        node.children = children.clone();
        node.cells = wanted.clone();
        self.flush_orphans();
        for ((row, column), child) in wanted.into_iter().zip(children) {
            let along = |start: f64, pinned: bool, base: f64| (start - if pinned { 0.0 } else { base }) as f32;
            let rect = Rect::new(
                inner.x + along(columns.start(column), column < pinned_columns, sideways.base),
                inner.y + along(rows.start(row), row < pinned_rows, down.base),
                columns.extent(column),
                rows.extent(row),
            );
            self.place_at(child, rect, pass);
            self.at_mut(child).pinned = (column < pinned_columns, row < pinned_rows);
        }
        self.leave(outside);
        self.check_held(index, pass);
    }
}

/// As CSS's flexible lengths: whatever a limit stops from taking its share is settled, and the rest share again.
fn shared_out(
    space: f32,
    places: &[usize],
    weight: impl Fn(&usize) -> f32,
    limit: impl Fn(usize, f32) -> f32,
) -> Vec<f32> {
    let mut settled: Vec<Option<f32>> = vec![None; places.len()];
    loop {
        let open = || places.iter().zip(&settled).filter(|(_, size)| size.is_none());
        let weights: f32 = open().map(|(place, _)| weight(place)).sum();
        let left = (space - settled.iter().flatten().sum::<f32>()).max(0.0);
        let share = |place: &usize| left * weight(place) / weights;
        let offs: Vec<f32> = places.iter().map(|place| limit(*place, share(place)) - share(place)).collect();
        let over: f32 = open().map(|(place, _)| limit(*place, share(place)) - share(place)).sum();
        let sizes: Vec<f32> = places.iter().map(|place| limit(*place, share(place))).collect();
        let mut stopped = false;
        for ((size, off), limited) in settled.iter_mut().zip(offs).zip(&sizes) {
            let binds = over.abs() > 0.01 && off * over > 0.0;
            if size.is_none() && binds {
                *size = Some(*limited);
                stopped = true;
            }
        }
        if !stopped {
            return settled.into_iter().zip(sizes).map(|(size, limited)| size.unwrap_or(limited)).collect();
        }
    }
}
