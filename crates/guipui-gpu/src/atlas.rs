//! Letters and pictures, packed into textures.

use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

pub const ATLAS_SIZE: u32 = 2048;
pub const ATLAS_LIMIT: u32 = 4096;
/// The longest side of a picture that's packed in with others.
pub const PACKED_LIMIT: u32 = 256;
/// Stops bilinear sampling bleeding into a neighbour.
const PADDING: u32 = 1;

#[derive(Clone, Debug)]
pub struct AtlasUpload {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasEntry {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Entries keep their raster alive, so its address can't be reused as another's key.
pub struct Atlas {
    pub size: u32,
    pub pixels: Vec<u8>,
    entries: HashMap<usize, (AtlasEntry, Arc<dyn Any + Send + Sync>)>,
    cursor_x: u32,
    cursor_y: u32,
    shelf: u32,
    pub dirty: bool,
    pub uploads: Vec<AtlasUpload>,
}

impl Atlas {
    pub fn new(size: u32) -> Atlas {
        Atlas {
            size,
            pixels: vec![0; (size * size * 4) as usize],
            entries: HashMap::new(),
            cursor_x: 0,
            cursor_y: 0,
            shelf: 0,
            dirty: true,
            uploads: Vec::new(),
        }
    }

    pub fn grow(&mut self, limit: u32) -> bool {
        if self.size * 2 > limit {
            return false;
        }
        let (old, size) = (self.size, self.size * 2);
        let mut pixels = vec![0; (size * size * 4) as usize];
        for row in 0..old {
            let from = (row * old * 4) as usize;
            let to = (row * size * 4) as usize;
            pixels[to..to + (old * 4) as usize].copy_from_slice(&self.pixels[from..from + (old * 4) as usize]);
        }
        self.pixels = pixels;
        self.size = size;
        self.uploads.clear();
        (self.cursor_x, self.cursor_y, self.shelf) = (0, self.cursor_y + self.shelf, 0);
        self.dirty = true;
        true
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
        self.entries.clear();
        (self.cursor_x, self.cursor_y, self.shelf) = (0, 0, 0);
        self.dirty = true;
        self.uploads.clear();
    }

    pub fn entry<T: Any + Send + Sync>(
        &mut self,
        source: &Arc<T>,
        width: u32,
        height: u32,
        texel: impl Fn(u32, u32) -> [u8; 4],
    ) -> Option<AtlasEntry> {
        self.pack(source, width, height, texel, false)
    }

    pub fn entry_clamped<T: Any + Send + Sync>(
        &mut self,
        source: &Arc<T>,
        width: u32,
        height: u32,
        texel: impl Fn(u32, u32) -> [u8; 4],
    ) -> Option<AtlasEntry> {
        self.pack(source, width, height, texel, true)
    }

    fn pack<T: Any + Send + Sync>(
        &mut self,
        source: &Arc<T>,
        width: u32,
        height: u32,
        texel: impl Fn(u32, u32) -> [u8; 4],
        clamped: bool,
    ) -> Option<AtlasEntry> {
        let key = Arc::as_ptr(source) as *const () as usize;
        if let Some((entry, _)) = self.entries.get(&key) {
            return Some(*entry);
        }
        let (padded_width, padded_height) = (width + PADDING * 2, height + PADDING * 2);
        if self.cursor_x + padded_width > self.size {
            (self.cursor_x, self.cursor_y, self.shelf) = (0, self.cursor_y + self.shelf, 0);
        }
        if padded_width > self.size || self.cursor_y + padded_height > self.size {
            return None;
        }
        let entry = AtlasEntry { x: self.cursor_x + PADDING, y: self.cursor_y + PADDING, width, height };
        for row in 0..height {
            for column in 0..width {
                let at = (((entry.y + row) * self.size + entry.x + column) * 4) as usize;
                self.pixels[at..at + 4].copy_from_slice(&texel(column, row));
            }
        }
        if width > 0 && height > 0 {
            let (left, top) = (entry.x - PADDING, entry.y - PADDING);
            for row in 0..padded_height {
                for column in 0..padded_width {
                    let inside =
                        (PADDING..PADDING + width).contains(&column) && (PADDING..PADDING + height).contains(&row);
                    if inside {
                        continue;
                    }
                    let nearest_column = column.saturating_sub(PADDING).min(width - 1);
                    let nearest_row = row.saturating_sub(PADDING).min(height - 1);
                    let at = (((top + row) * self.size + left + column) * 4) as usize;
                    // Clear black would darken the edge as it's blended with it.
                    let [red, green, blue, alpha] = texel(nearest_column, nearest_row);
                    let alpha = if clamped { alpha } else { 0 };
                    self.pixels[at..at + 4].copy_from_slice(&[red, green, blue, alpha]);
                }
            }
        }
        self.cursor_x += padded_width;
        self.shelf = self.shelf.max(padded_height);
        if !self.dirty {
            let (x, y) = (entry.x - PADDING, entry.y - PADDING);
            let mut pixels = Vec::with_capacity((padded_width * padded_height * 4) as usize);
            for row in y..y + padded_height {
                let at = ((row * self.size + x) * 4) as usize;
                pixels.extend_from_slice(&self.pixels[at..at + (padded_width * 4) as usize]);
            }
            self.uploads.push(AtlasUpload { x, y, width: padded_width, height: padded_height, pixels });
        }
        self.entries.insert(key, (entry, source.clone()));
        Some(entry)
    }
}
