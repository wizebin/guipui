use std::sync::Arc;

use guipui::history::Change;

use crate::document::Document;
use crate::raster::TILE_PIXELS;

pub const MOST_KEPT: usize = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    LayerOpacity(u64),
    DragFrame(u64),
    DragLayer(u64),
}

#[derive(Clone, PartialEq)]
pub struct Step {
    pub document: Arc<Document>,
    pub frame: usize,
    pub layer: usize,
}

pub fn change(run: Option<Run>, tiles: usize) -> Change {
    let change = Change::default().weight(tiles * TILE_PIXELS * 4);
    match run {
        Some(run) => change.run(format!("{run:?}")),
        None => change,
    }
}
