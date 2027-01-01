use std::iter::successors;

use crate::element::TextContent;
use crate::geometry::{Rect, Size};
use crate::id::NodeId;
use crate::paint::display::{DrawCommand, Hints};
use crate::style::{Align, Float};
use crate::ui::Ui;

impl<M: Clone + 'static> Ui<M> {
    pub fn set_inspect(&mut self, inspect: bool) {
        self.inspect = inspect;
        self.undrawn = true;
    }

    pub fn inspecting(&self) -> bool {
        self.inspect
    }

    pub(super) fn inspection(&self, panel: Option<usize>) -> Vec<DrawCommand> {
        let Some(position) = self.pointer_at.filter(|_| self.inspect) else { return Vec::new() };
        let found = self.hit(position, |_| true).filter(|index| self.layout.panel_of(*index) == panel);
        let Some(index) = found else { return Vec::new() };
        let node = &self.layout.nodes[index];
        let outline = |rect: Rect, color: crate::paint::Color| DrawCommand::Rect {
            rect,
            fill: color.with_alpha(0.12),
            radius: crate::paint::Corners::ZERO,
            border: Some(crate::paint::Border { width: 1.0, colors: crate::paint::Sides::all(color) }),
        };
        let role = crate::access::access_tree(&self.layout, self.focus).into_iter().find(|access| access.id == node.id);
        let what = match (&node.key, role) {
            (Some(key), Some(access)) => format!("{key} · {:?}", access.role),
            (Some(key), None) => key.clone(),
            (None, Some(access)) => format!("{:?} {:?}", access.role, access.name),
            (None, None) => "element".to_owned(),
        };
        let Rect { x, y, width, height } = node.rect;
        let words = format!("{what} · {width:.0}×{height:.0} at {x:.0}, {y:.0}");
        let content = TextContent { size: 11.0, ..TextContent::new(words) };
        let text = self.measure.measure(&content, f32::INFINITY);
        let size = Size::new(text.width + 12.0, text.height + 8.0);
        let surface = self.surface(panel);
        let [whole, inside] = [node.rect, node.content_rect()].map(|rect| self.part_inside(index, rect));
        let corner = Float::above().gap(4).place(&whole, size, &surface);
        let label = Rect::new(corner.x, corner.y, size.width, size.height);
        let (pink, blue, ink) =
            (crate::paint::Color::hex(0xff_3d9a), crate::paint::Color::hex(0x3d_b8ff), crate::paint::Color::WHITE);
        vec![
            outline(whole, pink),
            outline(inside, blue),
            DrawCommand::Rect {
                rect: label,
                fill: crate::paint::Color::hex(0x20_1020),
                radius: 3.0.into(),
                border: None,
            },
            DrawCommand::Text {
                rect: Rect::new(label.x + 6.0, label.y + 4.0, text.width, text.height),
                content,
                color: ink,
                part: None,
            },
        ]
    }

    pub fn set_hints(&mut self, hints: Option<Hints>) {
        self.hints = hints;
        self.undrawn = true;
    }

    pub(super) fn follow_hint(&mut self) {
        let nodes = &self.layout.nodes;
        // Not of what a menu came from, for what's in the menu.
        let above = |index: &usize| nodes[*index].drawn_in();
        let hinted = |id: Option<NodeId>| {
            let index = self.layout.index.get(&id?).copied();
            successors(index, above).find(|index| nodes[*index].hint.is_some()).map(|index| nodes[index].id)
        };
        let about = hinted(self.hover).or_else(|| hinted(self.focus.filter(|_| !self.pointing)));
        if std::mem::take(&mut self.just_pressed) || !self.presses.is_empty() {
            self.hushed = about;
        } else if self.hushed != about {
            self.hushed = None;
        }
        let wanted = about.filter(|_| self.presses.is_empty() && self.hints.is_some() && self.hushed.is_none());
        if wanted != self.hinted.map(|(id, _)| id) {
            self.hinted = wanted.map(|id| (id, self.now));
            self.undrawn = true;
        }
    }

    pub(super) fn hint(&self, panel: Option<usize>) -> Vec<DrawCommand> {
        let (Some(style), Some((id, since))) = (self.hints, self.hinted) else { return Vec::new() };
        let found = self.layout.index.get(&id).copied().filter(|index| self.layout.panel_of(*index) == panel);
        let Some(index) = found else { return Vec::new() };
        let node = &self.layout.nodes[index];
        let Some(words) = node.hint.clone().filter(|_| self.now - since >= style.delay as f64) else {
            return Vec::new();
        };
        let content = TextContent { size: style.text_size, ..TextContent::new(words) };
        let (across, down) = (8.0, 5.0);
        let text = self.measure.measure(&content, style.max_width);
        let size = Size::new(text.width + across * 2.0, text.height + down * 2.0);
        let surface = self.surface(panel);
        let corner = Float::below().align(Align::Center).gap(6).place(&self.shown_inside(index), size, &surface);
        let rect = Rect::new(corner.x, corner.y, size.width, size.height);
        let words = Rect::new(rect.x + across, rect.y + down, text.width, text.height);
        vec![
            DrawCommand::Rect { rect, fill: style.background, radius: style.radius.into(), border: None },
            DrawCommand::Text { rect: words, content, color: style.color, part: None },
        ]
    }
}
