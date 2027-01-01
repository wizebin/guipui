use crate::element::{TextContent, Truncate};
use crate::event::PointerId;
use crate::geometry::{Insets, Point, Rect};
use crate::id::NodeId;
use crate::paint::display::DrawCommand;
use crate::paint::{Border, Color, Corners, Sides};
use crate::style::TextAlign;
use crate::ui::edit::{Marked, previous, word_round};
use crate::ui::layout::Content;
use crate::ui::tree::OVER;
use crate::ui::{Asking, Placing, Press, Ui};

const KNOB: f32 = 11.0;
const REACH: f32 = 22.0;
const HANDLE: Color = Color::hex(0x3b_82f6);
const LENS: (f32, f32) = (132.0, 44.0);
const LENS_ABOVE: f32 = 26.0;
/// A finger that's held still moves about this much.
const TREMBLE: f32 = 4.0;
const MAGNIFIED: f32 = 1.6;

/// The word a finger is on, or the one before the space it's on.
fn word_held(text: &str, under: usize) -> (usize, usize) {
    let (start, end) = word_round(text, under);
    if start > 0 && text[start..end].trim().is_empty() {
        word_round(text, previous(text, start, false))
    } else {
        (start, end)
    }
}

struct Handle {
    index: usize,
    knob: Point,
    stem: Rect,
    first: bool,
}

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn is_text(&self, index: usize) -> bool {
        self.layout.nodes[index].has_text_menu()
    }

    /// Where what's selected shows, on the panel it's on, that it begins and ends, and which each is in.
    fn selected_ends(&self) -> Option<[Option<(usize, Rect)>; 2]> {
        let shown = |(index, end): (usize, Rect)| (index, self.part_inside(index, end));
        Some(self.ends_laid_out()?.map(|end| end.map(shown)))
    }

    fn ends_laid_out(&self) -> Option<[Option<(usize, Rect)>; 2]> {
        let several = self.marked.as_ref().is_some_and(|marked| !marked.others.is_empty());
        let (index, boxes, origin) = match self.editing() {
            Some(editing) if !editing.carets.is_empty() => return None,
            None if several => return None,
            Some(editing) => {
                let index = self.layout.index.get(&editing.id).copied()?;
                let node = &self.layout.nodes[index];
                let Content::Input(content) = &node.content else { return None };
                let inner = node.content_rect();
                let centred = if content.multiline { 0.0 } else { ((inner.height - content.text.size) * 0.5).max(0.0) };
                (index, editing.selection, Point::new(inner.x, inner.y + centred) - editing.scroll)
            }
            None if self.is_together() => return self.ends_together(),
            None => {
                let index = self.layout.index.get(&self.marked.as_ref()?.id()).copied()?;
                let rect = self.layout.nodes[index].content_rect();
                (index, self.marking(index), Point::new(rect.x, rect.y))
            }
        };
        let (first, last) = (boxes.first()?.translate(origin), boxes.last()?.translate(origin));
        Some([
            Some((index, Rect { width: 0.0, ..first })),
            Some((index, Rect::new(last.right(), last.y, 0.0, last.height))),
        ])
    }

    fn handles(&self) -> Vec<Handle> {
        let Some([first, last]) = self.selected_ends().filter(|_| self.by_finger) else { return Vec::new() };
        let above = |(index, stem): (usize, Rect)| (index, Point::new(stem.x, stem.y - KNOB * 0.5), stem, true);
        let below = |(index, stem): (usize, Rect)| (index, Point::new(stem.x, stem.bottom() + KNOB * 0.5), stem, false);
        let made = first.map(above).into_iter().chain(last.map(below));
        made.map(|(index, knob, stem, first)| Handle { index, knob, stem, first }).collect()
    }

    /// All that's selected, with its handles, or the caret.
    pub(super) fn reach_of_handles(&self) -> Option<Rect> {
        let [first, last] = self.selected_ends()?;
        let ((index, first), (_, last)) = (first.or(last)?, last.or(first)?);
        let shown = self.shown_inside(index);
        let (top, bottom) = (first.y.max(shown.y) - KNOB, last.bottom().min(shown.bottom()) + KNOB);
        let (left, right) = if first.y == last.y { (first.x, last.x) } else { (shown.x, shown.right()) };
        let (left, right) = (left.max(shown.x), right.min(shown.right()));
        Some(Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0)))
    }

    pub(super) fn grab_handle(&mut self, position: Point) -> Option<usize> {
        let away = |handle: &Handle| {
            self.surface_at(handle.index, position).map_or(f32::INFINITY, |at| (handle.knob - at).length())
        };
        let handles = self.handles().into_iter().filter(|handle| away(handle) <= REACH);
        let Handle { index, first, .. } = handles.min_by(|one, other| away(one).total_cmp(&away(other)))?;
        let id = self.layout.nodes[index].id;
        self.close_text_menu();
        let index = self.layout.index.get(&id).copied()?;
        self.picked = None;
        if self.is_together() {
            self.hold_end(first);
            return Some(index);
        }
        if let Some(marked) = self.marked.as_ref().filter(|marked| marked.id() == id) {
            let (start, end) = marked.ends();
            let (anchor, caret) = if first { (end, start) } else { (start, end) };
            self.mark(id, anchor, caret);
        } else {
            let text = self.layout.nodes[index].text()?.to_owned();
            let (caret, anchor) = self.ends(id, &text);
            let (start, end) = (caret.min(anchor), caret.max(anchor));
            let (anchor, caret) = if first { (end, start) } else { (start, end) };
            self.place_caret(id, caret, anchor);
        }
        Some(index)
    }

    pub(super) fn tap_text(&mut self, index: usize, position: Point) {
        let node = &self.layout.nodes[index];
        let id = node.id;
        self.by_finger = true;
        if let Content::Input(content) = &node.content {
            let content = content.clone();
            let under = self.index_under(index, &content, position);
            let (caret, anchor) = self.ends(id, &content.text.text);
            let again = self.focus == Some(id) && (caret.min(anchor)..=caret.max(anchor)).contains(&under);
            if again && self.now - self.clicks.0 > self.click_seconds() {
                self.clicks = (self.now, position, 1);
                self.open_text_menu(index, Some(position));
                return;
            }
            self.edit_press(index, position);
        } else {
            let own = self.marked.as_ref().filter(|marked| marked.together.is_none() && marked.id() == id);
            let ends = own.map(|marked| marked.ends()).or_else(|| self.span_together(index));
            let inside = ends.is_some_and(|(start, end)| {
                let under = self.text_view(index).map(|view| self.mark_under(index, &view, position));
                start < end && under.is_some_and(|under| (start..=end).contains(&under))
            });
            if inside {
                self.open_text_menu(index, Some(position));
            } else if self.marked.take().is_some() {
                self.undrawn = true;
            }
        }
    }

    /// Whether this is a finger that has stayed where it went down, on something with no other use for that.
    pub(super) fn holds_for_menu(&self, press: &Press) -> bool {
        press.asking == Asking::Waits
            && !(press.selecting || press.exploring || press.captured)
            && press.dragging.is_none()
            && press.swiping.is_none()
            && press.thumb.is_none()
            && self.now - press.began >= self.hold_seconds()
    }

    /// What can be dragged by resting on it first waits for the finger to lift.
    pub(super) fn hold_for_menu(&mut self) -> Vec<M> {
        let ripe = |press: &Press| {
            let index = press.target.and_then(|id| self.layout.index.get(&id).copied());
            self.holds_for_menu(press) && index.is_some_and(|index| self.lifts(index).is_none())
        };
        let Some(place) = self.presses.iter().position(ripe) else { return Vec::new() };
        let (target, start) = (self.presses[place].target, self.presses[place].start);
        let opened = self.open_context(target, Some(start));
        self.presses[place].asking = if opened.consumed { Asking::Opened } else { Asking::Not };
        opened.messages
    }

    pub(super) fn hold_text(&mut self) {
        let ripe = |press: &Press| {
            !press.kind.is_precise()
                && !(press.selecting || press.exploring || press.captured)
                && press.dragging.is_none()
                && press.swiping.is_none()
                && press.thumb.is_none()
                && self.now - press.began >= self.hold_seconds()
                && press.target.and_then(|id| self.layout.index.get(&id)).is_some_and(|index| self.is_text(*index))
        };
        let Some(place) = self.presses.iter().position(ripe) else { return };
        let press = &mut self.presses[place];
        press.selecting = true;
        let (position, target) = (press.last, press.target);
        let Some(index) = target.and_then(|id| self.layout.index.get(&id).copied()) else { return };
        self.by_finger = true;
        let id = self.layout.nodes[index].id;
        if let Content::Input(content) = &self.layout.nodes[index].content {
            let content = content.clone();
            let under = self.index_under(index, &content, position);
            self.focus_pressed(id);
            self.picked = None;
            self.place_caret(id, under, under);
            self.presses[place].placing = Some(Placing { from: under, moved: false });
        } else if let Some(view) = self.text_view(index) {
            let under = self.mark_under(index, &view, position);
            let (start, end) = word_held(&view.shown.text, under);
            self.picked = Some((start, end));
            if !self.mark_in_group(id, start, end, true) {
                self.mark(id, start, end);
            }
        }
    }

    pub(super) fn carry_caret(&mut self, press_index: usize, index: usize, position: Point) {
        let Content::Input(content) = &self.layout.nodes[index].content else { return };
        let content = content.clone();
        let id = self.layout.nodes[index].id;
        let under = self.index_under(index, &content, position);
        let press = &mut self.presses[press_index];
        let went = (position - press.start).length() >= TREMBLE;
        let Some(placing) = &mut press.placing else { return };
        placing.moved |= went && under != placing.from;
        if placing.moved {
            self.place_caret(id, under, under);
            self.reveals_caret = content.code.is_some();
        }
    }

    fn pick_word(&mut self, index: usize, under: usize) {
        let node = &self.layout.nodes[index];
        let Content::Input(content) = &node.content else { return };
        let (id, words) = (node.id, content.text.text.clone());
        let (start, end) = match (content.is_empty(), content.masked) {
            (true, _) => (0, 0),
            (_, true) => (0, words.len()),
            _ => word_held(&words, under),
        };
        self.place_caret(id, end, start);
    }

    pub(super) fn release_text(&mut self, index: usize, placing: Option<Placing>) {
        match placing {
            Some(Placing { moved: true, .. }) => {
                self.undrawn = true;
                return;
            }
            Some(Placing { from, .. }) => self.pick_word(index, from),
            None => {}
        }
        let above = self.selected_ends().and_then(|[first, last]| {
            let ((_, first), (_, last)) = (first.or(last)?, last.or(first)?);
            Some(Point::new(first.x, last.bottom().max(first.bottom()) + KNOB * 1.5))
        });
        self.open_text_menu_keeping(index, above);
    }

    fn holding(&self) -> Option<(PointerId, Point, usize)> {
        let press = self.presses.iter().find(|press| press.selecting && !press.kind.is_precise())?;
        let marked = self.marked.as_ref().filter(|_| self.drags_together(press)).map(Marked::id);
        let index = self.layout.index.get(&marked.or(press.target)?).copied()?;
        Some((press.pointer, press.last, index))
    }

    pub(super) fn touch_marks(&self, panel: Option<usize>) -> Vec<DrawCommand> {
        let mut commands = Vec::new();
        let menu = self.layout.get(NodeId::ROOT.keyed(OVER)).map(|menu| menu.rect);
        for Handle { index, knob, stem, .. } in self.handles() {
            if self.layout.panel_of(index) != panel {
                continue;
            }
            let node = &self.layout.nodes[index];
            let clip = if self.moved().is_some() { self.shown_inside(index) } else { node.clip };
            if clip.is_empty() || !clip.contains(Point::new(stem.x.clamp(clip.x, clip.right() - 0.5), stem.center().y))
            {
                continue;
            }
            // With no room to be clear of them, the menu is over them.
            if menu.is_some_and(|menu| !menu.intersect(&stem.inset(Insets::all(-KNOB))).is_empty()) {
                continue;
            }
            let fill = node.paint.selection.map_or(HANDLE, |marked| marked.with_alpha(1.0));
            let plain =
                |rect: Rect, radius: f32| DrawCommand::Rect { rect, fill, radius: Corners::all(radius), border: None };
            commands.push(plain(Rect::new(stem.x - 1.0, stem.y, 2.0, stem.height), 0.0));
            commands.push(plain(Rect::new(knob.x - KNOB * 0.5, knob.y - KNOB * 0.5, KNOB, KNOB), KNOB * 0.5));
        }
        commands.extend(self.lens(panel));
        commands
    }

    fn lens(&self, panel: Option<usize>) -> Vec<DrawCommand> {
        let held = self.holding().filter(|(_, _, index)| self.layout.panel_of(*index) == panel);
        let Some((_, finger, index)) = held else { return Vec::new() };
        let finger = self.beside(index, finger);
        let node = &self.layout.nodes[index];
        let Some((shown, line, along)) = self.line_at_caret(index) else { return Vec::new() };
        let (width, height) = LENS;
        let surface = self.surface(panel);
        let above = finger.y - LENS_ABOVE - height;
        let y = if above < 0.0 { finger.y + LENS_ABOVE } else { above };
        let x = (finger.x - width * 0.5).clamp(0.0, (surface.width - width).max(0.0));
        let lens = Rect::new(x, y, width, height);
        let ink = node.ink;
        let dark = ink.red + ink.green + ink.blue > 1.5;
        let back = if dark { Color::hex(0x1b_1f28) } else { Color::WHITE };
        let size = shown.size * MAGNIFIED;
        let center = lens.center();
        let text = TextContent { text: line.into(), size, ..shown };
        let start = Point::new(center.x - along * MAGNIFIED, center.y - size * 0.5);
        let edge = Border { width: 1.0, colors: Sides::all(ink.with_alpha(0.25)) };
        vec![
            DrawCommand::Shadow {
                rect: lens.translate(Point::new(0.0, 4.0)),
                color: Color::BLACK.with_alpha(0.35),
                radius: Corners::all(height * 0.5),
                blur: 12.0,
            },
            DrawCommand::Rect { rect: lens, fill: back, radius: Corners::all(height * 0.5), border: Some(edge) },
            DrawCommand::PushClip(Rect::new(lens.x + 12.0, lens.y + 1.0, width - 24.0, height - 2.0)),
            DrawCommand::Text { rect: Rect::new(start.x, start.y, 1.0e6, size), content: text, color: ink, part: None },
            DrawCommand::Rect {
                rect: Rect::new(center.x - 1.0, center.y - size * 0.65, 2.0, size * 1.3),
                fill: HANDLE,
                radius: Corners::ZERO,
                border: None,
            },
            DrawCommand::PopClip,
        ]
    }

    fn line_at_caret(&self, index: usize) -> Option<(TextContent, String, f32)> {
        let node = &self.layout.nodes[index];
        let (view, caret) = match &node.content {
            Content::Input(content) => {
                let view = self.view(index, content);
                let (caret, _) = self.ends(node.id, &content.text.text);
                let caret = content.shown_index(caret);
                (view, caret)
            }
            _ => (self.text_view(index)?, self.marked.as_ref().filter(|marked| marked.id() == node.id)?.caret()),
        };
        let (number, along) = view.place(caret);
        let (start, end) = view.span(number);
        let line = view.shown.text.get(start..end)?.trim_end_matches('\n').to_owned();
        let starts = view.lines.get(number)?.left();
        let plain =
            TextContent { align: TextAlign::Start, truncate: Truncate::None, spans: None, ..view.shown.clone() };
        Some((plain, line, along - starts))
    }
}
