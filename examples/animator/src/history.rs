use std::sync::Arc;

use crate::document::Document;
use crate::raster::TILE_PIXELS;

const MOST_STEPS: usize = 300;
const MOST_KEPT: usize = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    LayerOpacity(u64),
    DragFrame(u64),
    DragLayer(u64),
}

#[derive(Clone)]
pub struct Step {
    pub document: Arc<Document>,
    pub frame: usize,
    pub layer: usize,
    run: Option<Run>,
    kept: usize,
}

impl Step {
    pub fn new(document: Arc<Document>, frame: usize, layer: usize, run: Option<Run>, tiles: usize) -> Step {
        Step { document, frame, layer, run, kept: tiles * TILE_PIXELS * 4 }
    }
}

#[derive(Default)]
pub struct History {
    past: Vec<Step>,
    future: Vec<Step>,
}

impl History {
    pub fn record(&mut self, before: Step) {
        self.future.clear();
        if before.run.is_some() && self.past.last().is_some_and(|last| last.run == before.run) {
            return;
        }
        self.past.push(before);
        let mut kept: usize = self.past.iter().map(|step| step.kept).sum();
        while self.past.len() > MOST_STEPS || (kept > MOST_KEPT && self.past.len() > 1) {
            kept -= self.past.remove(0).kept;
        }
    }

    pub fn end_run(&mut self) {
        if let Some(last) = self.past.last_mut() {
            last.run = None;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo(&mut self, now: Step) -> Option<Step> {
        let step = self.past.pop()?;
        self.future.push(Step { kept: step.kept, ..now });
        Some(step)
    }

    pub fn redo(&mut self, now: Step) -> Option<Step> {
        let step = self.future.pop()?;
        self.past.push(Step { kept: step.kept, ..now });
        Some(step)
    }
}
