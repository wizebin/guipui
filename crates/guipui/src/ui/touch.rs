use crate::element::{TextContent, Truncate};
use crate::event::PointerId;
use crate::geometry::{Point, Rect};
use crate::paint::display::DrawCommand;
use crate::paint::{Border, Color, Corners, Sides};
use crate::style::TextAlign;
use crate::ui::edit::word_round;
use crate::ui::layout::Content;
use crate::ui::{Press, Ui};

const KNOB: f32 = 11.0;
const REACH: f32 = 22.0;
const HANDLE: Color = Color::hex(0x3b_82f6);
const LENS: (f32, f32) = (132.0, 44.0);
const LENS_ABOVE: f32 = 26.0;
const MAGNIFIED: f32 = 1.6;

impl<M: Clone> Ui<M> {
    pub(super) fn is_text(&self, index: usize) -> bool {
        self.layout.nodes[index].has_text_menu()
    }

    fn selected_ends(&self) -> Option<(usize, Rect, Rect)> {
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
            None => {
                let (id, boxes) = self.marking()?;
                let index = self.layout.index.get(&id).copied()?;
                let rect = self.layout.nodes[index].rect;
                (index, boxes, Point::new(rect.x, rect.y))
            }
        };
        let (first, last) = (boxes.first()?.translate(origin), boxes.last()?.translate(origin));
        Some((index, first, last))
    }

    fn handles(&self) -> Option<(usize, [Point; 2], [Rect; 2])> {
        let (index, first, last) = self.selected_ends().filter(|_| self.by_finger)?;
        let knobs = [Point::new(first.x, first.y - KNOB * 0.5), Point::new(last.right(), last.bottom() + KNOB * 0.5)];
        Some((
            index,
            knobs,
            [Rect::new(first.x, first.y, 0.0, first.height), Rect::new(last.right(), last.y, 0.0, last.height)],
        ))
    }

    pub(super) fn grab_handle(&mut self, position: Point) -> Option<usize> {
        let (index, knobs, _) = self.handles()?;
        let away = knobs.map(|knob| (knob - position).length());
        let first = away[0] < away[1];
        if away[0].min(away[1]) > REACH {
            return None;
        }
        let id = self.layout.nodes[index].id;
        self.close_text_menu();
        let index = self.layout.index.get(&id).copied()?;
        self.picked = None;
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
            let inside = self.marked.as_ref().filter(|marked| marked.id() == id).is_some_and(|marked| {
                let (start, end) = marked.ends();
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
            self.set_focus(Some(id));
            let whole = content.text.text.len();
            let word = if content.masked { (0, whole) } else { word_round(&content.text.text, under) };
            let (start, end) = if content.is_empty() { (0, 0) } else { word };
            self.picked = (start < end).then_some((start, end));
            self.place_caret(id, end, start);
        } else if let Some(view) = self.text_view(index) {
            let under = self.mark_under(index, &view, position);
            let (start, end) = word_round(&view.shown.text, under);
            self.picked = Some((start, end));
            self.mark(id, start, end);
        }
    }

    pub(super) fn release_text(&mut self, index: usize) {
        let above = self
            .selected_ends()
            .map(|(_, first, last)| Point::new(first.x, last.bottom().max(first.bottom()) + KNOB * 1.5));
        self.open_text_menu_keeping(index, above);
    }

    fn holding(&self) -> Option<(PointerId, Point, usize)> {
        let press = self.presses.iter().find(|press| press.selecting && !press.kind.is_precise())?;
        let index = self.layout.index.get(&press.target?).copied()?;
        Some((press.pointer, press.last, index))
    }

    pub(super) fn touch_marks(&self) -> Vec<DrawCommand> {
        let mut commands = Vec::new();
        if let Some((index, knobs, stems)) = self.handles() {
            let node = &self.layout.nodes[index];
            let clip = node.clip;
            if clip.is_empty() {
                return commands;
            }
            let fill = node.paint.selection.map_or(HANDLE, |marked| marked.with_alpha(1.0));
            for (knob, stem) in knobs.into_iter().zip(stems) {
                if !clip.contains(Point::new(stem.x.clamp(clip.x, clip.right() - 0.5), stem.center().y)) {
                    continue;
                }
                let plain = |rect: Rect, radius: f32| DrawCommand::Rect {
                    rect,
                    fill,
                    radius: Corners::all(radius),
                    border: None,
                };
                commands.push(plain(Rect::new(stem.x - 1.0, stem.y, 2.0, stem.height), 0.0));
                commands.push(plain(Rect::new(knob.x - KNOB * 0.5, knob.y - KNOB * 0.5, KNOB, KNOB), KNOB * 0.5));
            }
        }
        commands.extend(self.lens());
        commands
    }

    fn lens(&self) -> Vec<DrawCommand> {
        let Some((_, finger, index)) = self.holding() else { return Vec::new() };
        let node = &self.layout.nodes[index];
        let Some((shown, line, along)) = self.line_at_caret(index) else { return Vec::new() };
        let (width, height) = LENS;
        let surface = Rect::new(0.0, 0.0, self.size.width, self.size.height);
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
            DrawCommand::Text { rect: Rect::new(start.x, start.y, 1.0e6, size), content: text, color: ink },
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
