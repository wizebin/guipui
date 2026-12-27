use std::sync::Arc;

use super::{App, Tool};
use crate::operate::arrange::move_to;
use crate::operate::details::set_hidden;
use crate::operate::{Order, Spot};
use crate::shape::Kind;
use crate::xml::Key;

pub const ROW: f32 = 28.0;
const DRAG_SLOP: f32 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: Key,
    pub depth: usize,
    pub kind: Kind,
    pub name: Arc<str>,
    pub hidden: bool,
    pub open: Option<bool>,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    Above(usize),
    Into(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerDrag {
    pub key: Key,
    pub landing: Landing,
}

impl App {
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let selection = self.editor.selection();
        let holds = |key: Key| selection.iter().any(|chosen| *chosen != key && self.scene.contains(key, *chosen));
        let mut waiting: Vec<usize> = self.children(None);
        while let Some(place) = waiting.pop() {
            let item = &self.scene.items[place];
            let group = item.kind == Kind::Group;
            let open = group && (self.open_layers.contains(&item.key) || holds(item.key));
            rows.push(Row {
                key: item.key,
                depth: item.depth,
                kind: item.kind,
                name: item.name.clone(),
                hidden: item.hidden,
                open: group.then_some(open),
                selected: selection.contains(&item.key),
            });
            if open {
                waiting.extend(self.children(Some(place)));
            }
        }
        rows
    }

    fn children(&self, parent: Option<usize>) -> Vec<usize> {
        let mut children = Vec::new();
        let (mut place, end) = match parent {
            Some(parent) => (parent + 1, self.scene.items[parent].end),
            None => (0, self.scene.items.len()),
        };
        while place < end {
            children.push(place);
            place = self.scene.items[place].end;
        }
        children
    }

    pub(super) fn press_layer(&mut self, key: Key) {
        let modifiers = self.layer_modifiers.take().unwrap_or_default();
        if self.tool != Tool::Nodes || modifiers.shift {
            self.pick_tool(Tool::Select);
        }
        self.nodes.clear();
        self.scope = self.scene.parent(key);
        let mut chosen = self.editor.selection().to_vec();
        if modifiers.shift || modifiers.control || modifiers.meta {
            match chosen.iter().position(|other| *other == key) {
                Some(at) => drop(chosen.remove(at)),
                None => chosen.push(key),
            }
            self.editor.select(chosen);
        } else {
            self.editor.select([key]);
        }
    }

    pub(super) fn hide_layer(&mut self, key: Key, hidden: bool) {
        let label = if hidden { "hide" } else { "show" };
        let done = self.editor.perform(label, |drawing| set_hidden(drawing, &[key], hidden));
        self.report(done);
    }

    pub(super) fn drag_layer(&mut self, key: Key, down: f32) {
        if self.layer_drag.is_none() && (-DRAG_SLOP..ROW + DRAG_SLOP).contains(&down) {
            return;
        }
        let rows = self.rows();
        let Some(own) = rows.iter().position(|row| row.key == key) else { return };
        let place = (own as f32 + down / ROW).clamp(0.0, rows.len() as f32);
        let (over, within) = (place.floor() as usize, place.fract());
        let landing = match rows.get(over) {
            Some(row) if row.kind == Kind::Group && (0.25..0.75).contains(&within) && over != own => {
                Landing::Into(over)
            }
            _ => Landing::Above(place.round() as usize),
        };
        self.layer_drag = Some(LayerDrag { key, landing });
    }

    pub(super) fn drop_layer(&mut self) {
        let Some(LayerDrag { key, landing }) = self.layer_drag.take() else { return };
        let rows = self.rows();
        let spot = match landing {
            Landing::Into(row) => rows.get(row).map(|row| Spot { parent: Some(row.key), order: Order::Front }),
            // Rows run front to back, so the gap above a row is in front of it.
            Landing::Above(row) => match rows.get(row) {
                Some(below) => Some(Spot { parent: self.scene.parent(below.key), order: Order::InFrontOf(below.key) }),
                None => Some(Spot { parent: None, order: Order::Back }),
            },
        };
        let Some(spot) = spot else { return };
        let done = self.editor.perform("move layer", |drawing| move_to(drawing, &[key], spot));
        match done {
            Ok(()) => self.editor.select([key]),
            Err(refusal) => self.complain(refusal.to_string()),
        }
    }
}
