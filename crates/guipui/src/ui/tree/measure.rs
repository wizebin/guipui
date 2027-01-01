use crate::element::{Kind, MASK, Rows, TextContent, Truncate};
use crate::geometry::{Axis, Point, Size};
use crate::ui::tree::sizing::{
    bounds_on, clamp_on, content_inset, guessed, length_on, list_length, margin_total, resolve, tiles_across,
    with_aspect,
};
use crate::ui::tree::{CARET_ROOM, Flowed, MEASURE_MEMORY, Pass, Tree, WrapLine, child_id};

const MASKED_WIDTH: usize = 12;

/// A word longer than this many letters' heights is broken rather than kept whole.
const LONGEST_WORD: f32 = 16.0;

/// The room that text needs for no word to be broken, as CSS's `min-content`.
fn least_width(content: &TextContent, pass: Pass) -> f32 {
    if content.truncate != Truncate::None {
        return 0.0;
    }
    let mut longest: f32 = 0.0;
    for line in pass.measure.lines(content, f32::INFINITY).iter() {
        let mut word = 0.0;
        for letter in &line.letters {
            let first = content.text[letter.part.clone()].chars().next().unwrap_or(' ');
            // Chinese and Japanese can break between any two.
            let apart = first.is_whitespace() || first >= '\u{2E80}';
            word = if apart { 0.0 } else { word + letter.width };
            longest = longest.max(word);
        }
    }
    longest.ceil().min(content.size * LONGEST_WORD)
}

impl<M: Clone + 'static> Tree<M> {
    pub(crate) fn layout(&mut self, pass: Pass) {
        self.reclaim();
        if let Some(root) = self.root {
            self.at_mut(root).offset = Point::ZERO;
            self.place(root, pass.screen, pass);
        }
        if let Some(over) = self.over {
            self.place_float(over, pass);
        }
        for id in std::mem::take(&mut self.to_lay_out_again) {
            if let Some(index) = self.index.get(&id).copied() {
                self.at_mut(index).assumed_length = None;
                self.mark(index, true);
            }
        }
    }

    pub(super) fn in_flow(&self, child: usize) -> bool {
        let node = self.at(child);
        let style = &node.style;
        !node.is_apart() && !style.absolute && self.is_present(child)
    }

    pub(super) fn is_present(&self, child: usize) -> bool {
        let node = self.at(child);
        !node.style.put_away && !matches!(node.kind, Kind::Hole)
    }

    pub(super) fn flow(&self, index: usize) -> Vec<Flowed> {
        let children = self.at(index).children.iter().copied().filter(|child| self.in_flow(*child));
        children
            .map(|child| {
                let node = self.at(child);
                let scrolls = matches!(node.kind, Kind::Scroll { .. } | Kind::List { .. } | Kind::Grid { .. });
                Flowed { child, style: node.style, scrolls }
            })
            .collect()
    }

    pub(super) fn measure(&mut self, index: usize, available: Size, pass: Pass) -> Size {
        let node = self.at(index);
        if let Some((_, size)) = node.measured.iter().find(|(offered, _)| *offered == available) {
            return *size;
        }
        let (style, border) = (node.style, node.border);
        let inset = content_inset(&style, border);
        let (width, height) = with_aspect(
            &style,
            resolve(style.width, available.width, pass.screen.width),
            resolve(style.height, available.height, pass.screen.height),
        );
        // Bounds apply first, so what wraps inside wraps at its real width.
        let bound = |axis: Axis, size: Option<f32>, available: f32| match size {
            Some(size) => clamp_on(&style, axis, size, available, pass.screen),
            None => bounds_on(&style, axis)
                .1
                .and_then(|max| resolve(max, available, axis.main(pass.screen)))
                .map_or(available, |max| available.min(max)),
        };
        let content = if width.is_some() && height.is_some() {
            Size::ZERO
        } else {
            let inner = Size::new(
                (bound(Axis::Horizontal, width, available.width) - inset.horizontal()).max(0.0),
                (bound(Axis::Vertical, height, available.height) - inset.vertical()).max(0.0),
            );
            let content = self.content_size(index, inner, pass);
            for (axis, told) in [(Axis::Horizontal, width), (Axis::Vertical, height)] {
                if told.is_none() {
                    self.sized_by(index, axis);
                }
            }
            Size::new(content.width + inset.horizontal(), content.height + inset.vertical())
        };
        let size = Size::new(
            clamp_on(&style, Axis::Horizontal, width.unwrap_or(content.width), available.width, pass.screen),
            clamp_on(&style, Axis::Vertical, height.unwrap_or(content.height), available.height, pass.screen),
        );
        let measured = &mut self.at_mut(index).measured;
        if measured.len() >= MEASURE_MEMORY {
            measured.remove(0);
        }
        measured.push((available, size));
        size
    }

    fn content_size(&mut self, index: usize, available: Size, pass: Pass) -> Size {
        let node = self.at(index);
        let gap = node.style.gap;
        match &node.kind {
            Kind::Line { axis } => {
                let axis = *axis;
                self.line_content(index, axis, available, gap, pass)
            }
            Kind::Scroll { axis } => {
                let axis = *axis;
                let unbounded = axis.size(f32::INFINITY, axis.cross(available));
                self.line_content(index, axis, unbounded, gap, pass)
            }
            Kind::Wrap { axis } => {
                let axis = *axis;
                let lines = self.wrap_lines(index, axis, available, gap, pass);
                let main = lines.iter().map(|line| line.fit).fold(0.0, f32::max);
                let crosses = lines.iter().map(|line| line.cross).sum::<f32>();
                axis.size(main, crosses + gap * lines.len().saturating_sub(1) as f32)
            }
            Kind::Tiles { min } => {
                let min = *min;
                let (_, rows) = self.tile_rows(index, min, available.width, gap, pass);
                let tall: f32 = rows.iter().map(|(height, _)| height).sum();
                Size::new(
                    if available.width.is_finite() { available.width } else { min },
                    tall + gap * rows.len().saturating_sub(1) as f32,
                )
            }
            Kind::Stack => {
                let mut widest = Size::ZERO;
                for Flowed { child, style, .. } in self.flow(index) {
                    let size = self.measure(child, available, pass);
                    widest.width = widest.width.max(size.width + margin_total(&style, Axis::Horizontal));
                    widest.height = widest.height.max(size.height + margin_total(&style, Axis::Vertical));
                }
                widest
            }
            Kind::List { axis, count, extent, rows: Rows::Tiled { min }, .. } => {
                let (axis, across) = (*axis, axis.cross(available));
                let lines = count.div_ceil(tiles_across(across, *min, gap));
                axis.size(list_length(lines, *extent, gap) as f32, if across.is_finite() { across } else { *min })
            }
            Kind::List { axis, count, extent, rows: Rows::Fitted, .. } => {
                let guess = list_length(*count, guessed(*extent), gap);
                let (axis, length) = (*axis, node.uneven.as_ref().map_or(guess, |uneven| uneven.total()));
                self.at_mut(index).assumed_length = Some(length);
                axis.size(length as f32, self.row_cross(index, axis.size(f32::INFINITY, axis.cross(available)), pass))
            }
            Kind::List { axis, count, extent, .. } => {
                let (axis, count, extent) = (*axis, *count, *extent);
                let cross = self.row_cross(index, axis.size(extent, axis.cross(available)), pass);
                axis.size(list_length(count, extent, gap) as f32, cross)
            }
            Kind::Grid { rows, columns, .. } => Size::new(columns.total() as f32, rows.total() as f32),
            Kind::Text(content) if node.children.is_empty() => {
                let width = if available.width > 0.0 { available.width } else { least_width(content, pass) };
                pass.measure.measure(content, width)
            }
            Kind::Text(_) => {
                let content = self.with_rooms(index, available.width, pass);
                pass.measure.measure(&content, available.width)
            }
            Kind::Input(content) if content.code.is_some() => {
                let size = pass.measure.measure(&content.shown(), f32::INFINITY);
                Size::new(size.width + CARET_ROOM, size.height)
            }
            Kind::Input(content) => {
                let line = pass
                    .measure
                    .measure(&TextContent { text: " ".into(), spans: None, ..content.text.clone() }, f32::INFINITY);
                let wide = if content.multiline { available.width } else { f32::INFINITY };
                // Any wider for a longer password, and its size would tell how long it is.
                let shown = match content.masked && !content.is_empty() {
                    true => TextContent {
                        text: MASK.to_string().repeat(MASKED_WIDTH).into(),
                        spans: None,
                        ..content.text.clone()
                    },
                    false => content.shown(),
                };
                let shown = pass.measure.measure(&shown, wide);
                Size::new(shown.width, if content.multiline { shown.height.max(line.height) } else { line.height })
            }
            Kind::Image(source) => source.size(),
            Kind::Strokes(strokes) => strokes.size(),
            Kind::Hole | Kind::Part(_) => Size::ZERO,
            Kind::Component(_) => unreachable!("components are rendered before they're mounted"),
        }
    }

    /// The children among a text's words, as against those over them.
    pub(super) fn among_words(&self, index: usize) -> Vec<usize> {
        let children = self.at(index).children.iter().copied();
        children.filter(|child| !matches!(self.at(*child).kind, Kind::Part(_))).collect()
    }

    pub(super) fn with_rooms(&mut self, index: usize, width: f32, pass: Pass) -> TextContent {
        let available = Size::new(width, f32::INFINITY);
        let mut rooms = Vec::new();
        for child in self.among_words(index) {
            let style = self.at(child).style;
            rooms.push(if self.in_flow(child) {
                let size = self.measure(child, available, pass);
                let (wide, tall) = [Axis::Horizontal, Axis::Vertical].map(|axis| margin_total(&style, axis)).into();
                Size::new(size.width + wide, size.height + tall)
            } else {
                Size::ZERO
            });
        }
        let Kind::Text(content) = &self.at(index).kind else { unreachable!("only text has words") };
        TextContent { spans: content.spans.as_ref().map(|spans| spans.with_rooms(&rooms)), ..content.clone() }
    }

    fn row_cross(&mut self, index: usize, available: Size, pass: Pass) -> f32 {
        let node = self.at(index);
        let Kind::List { axis, count: 1.., build, .. } = &node.kind else { return 0.0 };
        let (axis, build) = (*axis, build.clone());
        if !node.rows_stale
            && node.rows.0 == 0
            && let Some(first) = node.children.first().copied()
        {
            return axis.cross(self.measure(first, available, pass));
        }
        let (first_shown, fresh) = (node.rows.0, !node.rows_stale);
        let row = build(0);
        let list = node.id;
        let (row_id, row_scope) = child_id(list, &node.scope.rows(list), &row, 0);
        let outside = self.enter(index);
        let kept = self.at(index).children.clone();
        if fresh {
            let held_first = self.at(index).cells.first().is_some_and(|(row, _)| *row == 0);
            let others = kept.len() - usize::from(held_first && first_shown > 0);
            self.keep_seen(list, kept[..others].iter().copied());
        }
        let built = self.reconcile(Some(index), &row, row_id, &row_scope);
        let cross = axis.cross(self.measure(built, available, pass));
        // A row that's scrolled away stays while it has the focus.
        if !kept.contains(&built) {
            self.unmount(built);
        }
        self.leave(outside);
        cross
    }

    pub(super) fn narrowest(&mut self, index: usize, axis: Axis, cross: f32, pass: Pass) -> f32 {
        let node = self.at(index);
        let style = node.style;
        let inset = content_inset(&style, node.border);
        let inset_main = axis.main(Size::new(inset.horizontal(), inset.vertical()));
        let inset_cross = axis.cross(Size::new(inset.horizontal(), inset.vertical()));
        let content = self.content_size(index, axis.size(0.0, (cross - inset_cross).max(0.0)), pass);
        let floor = axis.main(content) + inset_main;
        self.sized_by(index, axis);
        match bounds_on(&style, axis).0 {
            Some(min) => floor.max(resolve(min, 0.0, axis.main(pass.screen)).unwrap_or(0.0)),
            None => floor,
        }
    }

    /// Its size this way came from what's in it.
    fn sized_by(&mut self, index: usize, along: Axis) {
        let node = self.at_mut(index);
        node.by_first |= matches!(node.kind, Kind::List { axis, .. } if axis.other() == along);
    }

    /// How far it reaches across a line that has given it `main` along that, whatever it asked for.
    pub(super) fn across(&mut self, index: usize, axis: Axis, main: f32, room: f32, pass: Pass) -> f32 {
        let node = self.at(index);
        let (style, cross_axis) = (node.style, axis.other());
        let asked = resolve(length_on(&style, axis), main, axis.main(pass.screen));
        let settled = resolve(length_on(&style, cross_axis), room, cross_axis.main(pass.screen)).is_some();
        if settled || style.aspect.is_some() || asked.is_none_or(|asked| (asked - main).abs() < 0.01) {
            return axis.cross(self.measure(index, axis.size(main, room), pass));
        }
        let inset = content_inset(&style, node.border);
        let inset = Size::new(inset.horizontal(), inset.vertical());
        let inner = axis.size((main - axis.main(inset)).max(0.0), (room - axis.cross(inset)).max(0.0));
        let cross = axis.cross(self.content_size(index, inner, pass)) + axis.cross(inset);
        self.sized_by(index, cross_axis);
        clamp_on(&style, cross_axis, cross, room, pass.screen)
    }

    pub(super) fn line_content(&mut self, index: usize, axis: Axis, available: Size, gap: f32, pass: Pass) -> Size {
        let mut main = 0.0;
        let mut cross: f32 = 0.0;
        let flow = self.flow(index);
        // A child squeezed along the line may reach further across it, as when text wraps.
        let given = axis.main(available).is_finite().then(|| self.line_mains(&flow, axis, gap, available, pass).0);
        for (place, Flowed { child, style, .. }) in flow.iter().enumerate() {
            let size = self.measure(*child, available, pass);
            main += axis.main(size) + margin_total(style, axis);
            let across = match given.as_ref().map(|given| given[place]) {
                Some(given) if (given - axis.main(size)).abs() > 0.01 => {
                    self.across(*child, axis, given, axis.cross(available), pass)
                }
                _ => axis.cross(size),
            };
            cross = cross.max(across + margin_total(style, axis.other()));
        }
        axis.size(main + gap * flow.len().saturating_sub(1) as f32, cross)
    }

    pub(super) fn wrap_lines(
        &mut self,
        index: usize,
        axis: Axis,
        available: Size,
        gap: f32,
        pass: Pass,
    ) -> Vec<WrapLine> {
        let space = axis.main(available);
        let mut lines: Vec<WrapLine> = Vec::new();
        for Flowed { child, style, .. } in self.flow(index) {
            let size = self.measure(child, available, pass);
            let main = axis.main(size) + margin_total(&style, axis);
            let cross = axis.cross(size) + margin_total(&style, axis.other());
            match lines.last_mut() {
                Some(line) if line.main + gap + main <= space + 0.01 => {
                    line.main += gap + main;
                    line.fit = line.main;
                    line.cross = line.cross.max(cross);
                    line.items.push((child, size));
                }
                _ => lines.push(WrapLine { fit: main, main, cross, items: vec![(child, size)] }),
            }
        }
        if space.is_finite() {
            lines.iter_mut().for_each(|line| self.grow(line, axis, space, axis.cross(available), pass));
        }
        lines
    }

    /// Shares what's left of a line among those that `expand`.
    fn grow(&mut self, line: &mut WrapLine, axis: Axis, space: f32, room: f32, pass: Pass) {
        let weights: f32 = line.items.iter().map(|(child, _)| self.at(*child).style.expand).sum();
        let left = space - line.main;
        if weights <= 0.0 || left <= 0.01 {
            return;
        }
        line.cross = 0.0;
        for (child, size) in &mut line.items {
            let style = self.at(*child).style;
            if style.expand > 0.0 {
                let grown = axis.main(*size) + left * style.expand / weights;
                let main = clamp_on(&style, axis, grown, space, pass.screen);
                line.main += main - axis.main(*size);
                *size = axis.size(main, self.across(*child, axis, main, room, pass));
            }
            line.cross = line.cross.max(axis.cross(*size) + margin_total(&style, axis.other()));
        }
    }

    pub(super) fn tile_rows(
        &mut self,
        index: usize,
        min: f32,
        width: f32,
        gap: f32,
        pass: Pass,
    ) -> (f32, Vec<(f32, Vec<usize>)>) {
        let flow = self.flow(index);
        let width = if width.is_finite() { width } else { min };
        let across = (((width + gap) / (min.max(1.0) + gap)).floor() as usize).max(1);
        let wide = ((width - gap * (across - 1) as f32) / across as f32).max(0.0);
        let mut rows = Vec::new();
        for row in flow.chunks(across) {
            let heights = row.iter().map(|tile| self.measure(tile.child, Size::new(wide, f32::INFINITY), pass).height);
            let tall = heights.fold(0.0, f32::max);
            rows.push((tall, row.iter().map(|tile| tile.child).collect()));
        }
        (wide, rows)
    }
}
