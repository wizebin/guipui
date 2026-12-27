use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use crate::document::{Document, stack_cells};
use crate::raster::{Area, CLEAR, Flat, Pixel, Raster, TILE, TILE_PIXELS, Tile, Tiling, mul, over, scaled};

const CHECK: i32 = 16;
const CHECKS: [Pixel; 2] = [[236, 236, 236, 255], [212, 212, 212, 255]];
pub const EARLIER: [u8; 3] = [232, 62, 62];
pub const LATER: [u8; 3] = [30, 136, 229];
const TILES_TO_A_THREAD: usize = 16;
const MOST_THREADS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Onion {
    pub on: bool,
    pub before: u8,
    pub after: u8,
    pub strength: u8,
}

impl Default for Onion {
    fn default() -> Onion {
        Onion { on: true, before: 2, after: 1, strength: 110 }
    }
}

pub const MOST_ONIONS: u8 = 8;

#[derive(Clone, Copy, PartialEq)]
struct Wash {
    tint: [u8; 3],
    strength: u8,
}

#[derive(Clone)]
struct Sheet {
    cells: Vec<(Arc<Raster>, u8)>,
    wash: Option<Wash>,
}

#[derive(Clone)]
pub struct Scene {
    size: Tiling,
    paper: Option<[u8; 3]>,
    sheets: Vec<Sheet>,
}

impl Scene {
    pub fn new(document: &Document, frame: usize, onion: Option<Onion>, drawing: Option<(usize, &Raster)>) -> Scene {
        let mut sheets = Vec::new();
        if let Some(onion) = onion {
            let faded = |away: usize, count: u8| {
                let share = (usize::from(count) + 1 - away) as f32 / f32::from(count);
                (f32::from(onion.strength) * share).round() as u8
            };
            let earlier = (1..=usize::from(onion.before).min(frame))
                .rev()
                .map(|away| (frame - away, Wash { tint: EARLIER, strength: faded(away, onion.before) }));
            let left = document.frames.len() - 1 - frame;
            let later = (1..=usize::from(onion.after).min(left))
                .rev()
                .map(|away| (frame + away, Wash { tint: LATER, strength: faded(away, onion.after) }));
            sheets.extend(
                earlier.chain(later).map(|(at, wash)| Sheet { cells: document.shown_cells(at), wash: Some(wash) }),
            );
        }
        let mut cells = document.shown_cells(frame);
        if let Some((layer, raster)) = drawing
            && document.layers[layer].visible
        {
            let place = document.layers[..layer].iter().filter(|layer| layer.visible && layer.opacity > 0).count();
            if let Some(cell) = cells.get_mut(place) {
                cell.0 = Arc::new(raster.clone());
            }
        }
        sheets.push(Sheet { cells, wash: None });
        Scene { size: document.size, paper: (!document.transparent).then_some(document.paper), sheets }
    }

    fn cells(&self) -> impl Iterator<Item = &(Arc<Raster>, u8)> {
        self.sheets.iter().flat_map(|sheet| &sheet.cells)
    }

    fn changed_from(&self, old: &Scene) -> Vec<u32> {
        if self.size != old.size || self.paper != old.paper {
            return (0..self.size.count()).collect();
        }
        let mut changed = vec![false; self.size.count() as usize];
        let same_sheets = self.sheets.len() == old.sheets.len()
            && self.sheets.iter().zip(&old.sheets).all(|(mine, theirs)| {
                mine.wash == theirs.wash
                    && mine.cells.len() == theirs.cells.len()
                    && mine.cells.iter().zip(&theirs.cells).all(|(mine, theirs)| mine.1 == theirs.1)
            });
        if same_sheets {
            for ((mine, _), (theirs, _)) in self.cells().zip(old.cells()) {
                if !Arc::ptr_eq(mine, theirs) {
                    mine.changed_tiles(theirs).into_iter().for_each(|index| changed[index as usize] = true);
                }
            }
        } else {
            for (cell, _) in self.cells().chain(old.cells()) {
                cell.tiles().for_each(|(index, _)| changed[index as usize] = true);
            }
        }
        (0..self.size.count()).filter(|index| changed[*index as usize]).collect()
    }

    fn paper_tile(&self, index: u32) -> Tile {
        match self.paper {
            Some([red, green, blue]) => [[red, green, blue, 255]; TILE_PIXELS],
            None => {
                let area = self.size.area(index);
                std::array::from_fn(|place| {
                    let (x, y) = (area.left + place as i32 % TILE as i32, area.top + place as i32 / TILE as i32);
                    CHECKS[((x / CHECK + y / CHECK) % 2) as usize]
                })
            }
        }
    }

    fn compose(&self, index: u32) -> Tile {
        let mut tile = self.paper_tile(index);
        for sheet in &self.sheets {
            let Some(wash) = sheet.wash else {
                stack_cells(&mut tile, &sheet.cells, index);
                continue;
            };
            if sheet.cells.iter().all(|(cell, _)| cell.tile(index).is_none()) {
                continue;
            }
            let mut apart = [CLEAR; TILE_PIXELS];
            stack_cells(&mut apart, &sheet.cells, index);
            for (under, pixel) in tile.iter_mut().zip(&apart) {
                *under = over(washed(*pixel, wash), *under);
            }
        }
        tile
    }

    fn compose_all(&self, indices: &[u32]) -> Vec<(u32, Box<Tile>)> {
        let cores = thread::available_parallelism().map_or(1, usize::from).min(MOST_THREADS);
        let workers = indices.len().div_ceil(TILES_TO_A_THREAD).clamp(1, cores);
        let work = |part: &[u32]| part.iter().map(|index| (*index, Box::new(self.compose(*index)))).collect::<Vec<_>>();
        if workers == 1 {
            return work(indices);
        }
        thread::scope(|scope| {
            let parts = indices.chunks(indices.len().div_ceil(workers));
            let running: Vec<_> = parts.map(|part| scope.spawn(move || work(part))).collect();
            running.into_iter().flat_map(|worker| worker.join().unwrap_or_default()).collect()
        })
    }
}

fn washed(pixel: Pixel, wash: Wash) -> Pixel {
    let tinted: Pixel = std::array::from_fn(|channel| match channel {
        3 => pixel[3],
        _ => ((u16::from(mul(wash.tint[channel], pixel[3])) * 3 + u16::from(pixel[channel])) / 4) as u8,
    });
    scaled(tinted, wash.strength)
}

pub struct Stage {
    pub picture: Flat,
    scene: Option<Scene>,
    changes: u64,
    changed_at: Vec<u64>,
}

impl Stage {
    pub fn show(&mut self, scene: Scene) -> usize {
        let size = scene.size;
        let changed = match &self.scene {
            Some(old) => scene.changed_from(old),
            None => (0..size.count()).collect(),
        };
        if (self.picture.width, self.picture.height) != (size.width, size.height) {
            self.picture = Flat::new(size.width, size.height, CLEAR);
            self.changed_at = vec![0; size.count() as usize];
        }
        if !changed.is_empty() {
            self.changes += 1;
        }
        for (index, tile) in scene.compose_all(&changed) {
            self.picture.put_tile(&size.area(index), &tile);
            self.changed_at[index as usize] = self.changes;
        }
        self.scene = Some(scene);
        changed.len()
    }

    pub fn stamp(&self, area: &Area) -> u64 {
        let size = Tiling { width: self.picture.width, height: self.picture.height };
        size.touching(area).map(|index| self.changed_at[index as usize]).max().unwrap_or(0)
    }
}

#[derive(Clone)]
pub struct SharedStage(Arc<Mutex<Stage>>);

impl SharedStage {
    pub fn new() -> SharedStage {
        let picture = Flat::new(0, 0, CLEAR);
        SharedStage(Arc::new(Mutex::new(Stage { picture, scene: None, changes: 0, changed_at: Vec::new() })))
    }

    pub fn lock(&self) -> MutexGuard<'_, Stage> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl PartialEq for SharedStage {
    fn eq(&self, other: &SharedStage) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
