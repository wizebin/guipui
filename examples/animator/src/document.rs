use std::ops::RangeInclusive;
use std::sync::Arc;

use crate::raster::{Flat, Pixel, Raster, TILE_PIXELS, Tile, Tiling, over, scaled};

pub const MOST_LAYERS: usize = 64;
pub const MOST_FRAMES: usize = 5_000;
pub const LONGEST_HOLD: u16 = 240;
pub const LARGEST_SIDE: u32 = 8_192;
pub const FASTEST: u16 = 60;
pub const LONGEST_NAME: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub id: u64,
    pub hold: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: u8,
    pub cells: Vec<Arc<Raster>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub size: Tiling,
    pub rate: u16,
    pub paper: [u8; 3],
    pub transparent: bool,
    pub layers: Vec<Arc<Layer>>,
    pub frames: Vec<Frame>,
    pub next_id: u64,
}

#[derive(Clone, Debug)]
pub struct Copied {
    size: Tiling,
    holds: Vec<u16>,
    layers: Vec<(u64, Vec<Arc<Raster>>)>,
}

impl Copied {
    pub fn len(&self) -> usize {
        self.holds.len()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    #[default]
    Middle,
}

pub fn trimmed_name(name: &str) -> String {
    name.trim().chars().filter(|letter| !letter.is_control()).take(LONGEST_NAME).collect()
}

impl Document {
    pub fn new(width: u32, height: u32, rate: u16) -> Document {
        let mut document = Document {
            size: Tiling { width: width.clamp(1, LARGEST_SIDE), height: height.clamp(1, LARGEST_SIDE) },
            rate: rate.clamp(1, FASTEST),
            paper: [255; 3],
            transparent: false,
            layers: Vec::new(),
            frames: Vec::new(),
            next_id: 1,
        };
        document.add_frame(0);
        document.add_layer(0);
        document
    }

    fn fresh_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }

    fn blank(&self) -> Arc<Raster> {
        Arc::new(Raster::new(self.size.width, self.size.height))
    }

    pub fn cell(&self, layer: usize, frame: usize) -> &Arc<Raster> {
        &self.layers[layer].cells[frame]
    }

    pub fn set_cell(&mut self, layer: usize, frame: usize, raster: Raster) {
        Arc::make_mut(&mut self.layers[layer]).cells[frame] = Arc::new(raster);
    }

    pub fn layer_mut(&mut self, layer: usize) -> &mut Layer {
        Arc::make_mut(&mut self.layers[layer])
    }

    pub fn ticks(&self) -> u64 {
        self.frames.iter().map(|frame| u64::from(frame.hold)).sum()
    }

    pub fn frame_at_tick(&self, tick: u64) -> usize {
        let mut left = tick;
        for (index, frame) in self.frames.iter().enumerate() {
            match left.checked_sub(u64::from(frame.hold)) {
                Some(rest) => left = rest,
                None => return index,
            }
        }
        self.frames.len() - 1
    }

    pub fn first_tick(&self, frame: usize) -> u64 {
        self.frames[..frame].iter().map(|frame| u64::from(frame.hold)).sum()
    }

    pub fn add_frame(&mut self, at: usize) {
        let frame = Frame { id: self.fresh_id(), hold: 1 };
        self.frames.insert(at, frame);
        let blank = self.blank();
        for layer in &mut self.layers {
            Arc::make_mut(layer).cells.insert(at, blank.clone());
        }
    }

    pub fn copy_frames(&self, range: RangeInclusive<usize>) -> Copied {
        let cells = |layer: &Arc<Layer>| (layer.id, layer.cells[range.clone()].to_vec());
        Copied {
            size: self.size,
            holds: self.frames[range.clone()].iter().map(|frame| frame.hold).collect(),
            layers: self.layers.iter().map(cells).collect(),
        }
    }

    pub fn insert_frames(&mut self, at: usize, copied: &Copied) {
        let frames: Vec<Frame> = copied.holds.iter().map(|hold| Frame { id: self.fresh_id(), hold: *hold }).collect();
        self.frames.splice(at..at, frames);
        let blank = self.blank();
        let size = self.size;
        for layer in &mut self.layers {
            let from = copied.layers.iter().find(|(id, _)| *id == layer.id);
            let cells: Vec<Arc<Raster>> = match from {
                Some((_, cells)) if copied.size == size => cells.clone(),
                Some((_, cells)) => cells.iter().map(|cell| Arc::new(cell.moved_onto(size, (0, 0)))).collect(),
                None => vec![blank.clone(); copied.len()],
            };
            Arc::make_mut(layer).cells.splice(at..at, cells);
        }
    }

    pub fn remove_frames(&mut self, range: RangeInclusive<usize>) {
        self.frames.drain(range.clone());
        for layer in &mut self.layers {
            Arc::make_mut(layer).cells.drain(range.clone());
        }
        if self.frames.is_empty() {
            self.add_frame(0);
        }
    }

    pub fn move_frame(&mut self, from: usize, to: usize) {
        let frame = self.frames.remove(from);
        self.frames.insert(to, frame);
        for layer in &mut self.layers {
            let cells = &mut Arc::make_mut(layer).cells;
            let cell = cells.remove(from);
            cells.insert(to, cell);
        }
    }

    fn unused_layer_name(&self) -> String {
        let taken = |name: &String| self.layers.iter().any(|layer| layer.name == *name);
        (self.layers.len() + 1..).map(|number| format!("Layer {number}")).find(|name| !taken(name)).unwrap_or_default()
    }

    pub fn add_layer(&mut self, at: usize) {
        let layer = Layer {
            id: self.fresh_id(),
            name: self.unused_layer_name(),
            visible: true,
            locked: false,
            opacity: 255,
            cells: vec![self.blank(); self.frames.len()],
        };
        self.layers.insert(at, Arc::new(layer));
    }

    pub fn move_layer(&mut self, from: usize, to: usize) {
        let layer = self.layers.remove(from);
        self.layers.insert(to, layer);
    }

    pub fn resize(&mut self, size: Tiling, anchor: Anchor) {
        let by = match anchor {
            Anchor::TopLeft => (0, 0),
            Anchor::Middle => (
                (size.width as i32 - self.size.width as i32).div_euclid(2),
                (size.height as i32 - self.size.height as i32).div_euclid(2),
            ),
        };
        for layer in &mut self.layers {
            for cell in &mut Arc::make_mut(layer).cells {
                *cell = Arc::new(cell.moved_onto(size, by));
            }
        }
        self.size = size;
    }

    pub fn shown_cells(&self, frame: usize) -> Vec<(Arc<Raster>, u8)> {
        let shown = self.layers.iter().filter(|layer| layer.visible && layer.opacity > 0);
        shown.map(|layer| (layer.cells[frame].clone(), layer.opacity)).collect()
    }

    pub fn pixel(&self, frame: usize, x: i32, y: i32) -> Pixel {
        let [red, green, blue] = self.paper;
        let cells = self.shown_cells(frame);
        cells
            .iter()
            .fold([red, green, blue, 255], |under, (cell, opacity)| over(scaled(cell.pixel(x, y), *opacity), under))
    }

    pub fn flatten(&self, frame: usize, behind: Pixel) -> Flat {
        Document::flatten_cells(self.size, &self.shown_cells(frame), behind)
    }

    pub fn flatten_cells(size: Tiling, cells: &[(Arc<Raster>, u8)], behind: Pixel) -> Flat {
        let mut flat = Flat::new(size.width, size.height, behind);
        for index in 0..size.count() {
            if cells.iter().any(|(cell, _)| cell.tile(index).is_some()) {
                let mut tile = [behind; TILE_PIXELS];
                stack_cells(&mut tile, cells, index);
                flat.put_tile(&size.area(index), &tile);
            }
        }
        flat
    }
}

pub fn stack_cells(onto: &mut Tile, cells: &[(Arc<Raster>, u8)], index: u32) {
    for (cell, opacity) in cells {
        let Some(tile) = cell.tile(index) else { continue };
        match opacity {
            255 => onto.iter_mut().zip(tile.iter()).for_each(|(under, pixel)| *under = over(*pixel, *under)),
            _ => onto
                .iter_mut()
                .zip(tile.iter())
                .for_each(|(under, pixel)| *under = over(scaled(*pixel, *opacity), *under)),
        }
    }
}
