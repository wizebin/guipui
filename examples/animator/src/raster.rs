use std::collections::BTreeMap;
use std::sync::Arc;

/// Red, green, blue and alpha, with the colours already multiplied by the alpha, so none is ever above it.
pub type Pixel = [u8; 4];

pub const TILE: u32 = 64;
pub const TILE_PIXELS: usize = (TILE * TILE) as usize;
pub const CLEAR: Pixel = [0; 4];

pub type Tile = [Pixel; TILE_PIXELS];

pub fn mul(first: u8, second: u8) -> u8 {
    let product = u16::from(first) * u16::from(second) + 128;
    ((product + (product >> 8)) >> 8) as u8
}

pub fn scaled(pixel: Pixel, amount: u8) -> Pixel {
    pixel.map(|channel| mul(channel, amount))
}

/// Has no branches, so that whole tiles are blended several pixels at once.
pub fn over(top: Pixel, under: Pixel) -> Pixel {
    let kept = scaled(under, 255 - top[3]);
    std::array::from_fn(|channel| top[channel].wrapping_add(kept[channel]))
}

pub fn ink([red, green, blue]: [u8; 3], alpha: u8) -> Pixel {
    scaled([red, green, blue, 255], alpha)
}

pub fn straight(pixel: Pixel) -> Pixel {
    let alpha = u32::from(pixel[3]);
    if alpha == 0 {
        return CLEAR;
    }
    let whole = |channel: u8| ((u32::from(channel) * 255 + alpha / 2) / alpha).min(255) as u8;
    [whole(pixel[0]), whole(pixel[1]), whole(pixel[2]), pixel[3]]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub const NONE: Area = Area { left: 0, top: 0, right: 0, bottom: 0 };

    pub fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub fn within(&self, other: &Area) -> Area {
        Area {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    pub fn joined(&self, other: &Area) -> Area {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Area {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiling {
    pub width: u32,
    pub height: u32,
}

impl Tiling {
    pub fn across(&self) -> u32 {
        self.width.div_ceil(TILE)
    }

    pub fn count(&self) -> u32 {
        self.across() * self.height.div_ceil(TILE)
    }

    pub fn whole(&self) -> Area {
        Area { left: 0, top: 0, right: self.width as i32, bottom: self.height as i32 }
    }

    pub fn area(&self, index: u32) -> Area {
        let (left, top) = ((index % self.across() * TILE) as i32, (index / self.across() * TILE) as i32);
        Area { left, top, right: left + TILE as i32, bottom: top + TILE as i32 }.within(&self.whole())
    }

    pub fn touching(&self, area: &Area) -> impl Iterator<Item = u32> + use<> {
        let area = area.within(&self.whole());
        let across = self.across();
        let side = TILE as i32;
        let (rows, columns) = match area.is_empty() {
            true => (0..0, 0..0),
            false => (area.top / side..(area.bottom - 1) / side + 1, area.left / side..(area.right - 1) / side + 1),
        };
        rows.flat_map(move |row| columns.clone().map(move |column| row as u32 * across + column as u32))
    }
}

pub fn place_in_tile(x: i32, y: i32) -> usize {
    ((y as u32 % TILE) * TILE + x as u32 % TILE) as usize
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub tiling: Tiling,
    tiles: BTreeMap<u32, Arc<Tile>>,
}

impl Raster {
    pub fn new(width: u32, height: u32) -> Raster {
        Raster { tiling: Tiling { width, height }, tiles: BTreeMap::new() }
    }

    pub fn is_blank(&self) -> bool {
        self.tiles.is_empty()
    }

    pub fn tile(&self, index: u32) -> Option<&Arc<Tile>> {
        self.tiles.get(&index)
    }

    pub fn tiles(&self) -> impl Iterator<Item = (u32, &Arc<Tile>)> {
        self.tiles.iter().map(|(index, tile)| (*index, tile))
    }

    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    pub fn set_tile(&mut self, index: u32, tile: Arc<Tile>) {
        self.tiles.insert(index, tile);
    }

    pub fn tile_mut(&mut self, index: u32) -> &mut Tile {
        Arc::make_mut(self.tiles.entry(index).or_insert_with(|| Arc::new([CLEAR; TILE_PIXELS])))
    }

    pub fn drop_blank_tiles(&mut self) {
        self.tiles.retain(|_, tile| tile.iter().any(|pixel| *pixel != CLEAR));
    }

    pub fn pixel(&self, x: i32, y: i32) -> Pixel {
        let whole = self.tiling.whole();
        if x < 0 || y < 0 || x >= whole.right || y >= whole.bottom {
            return CLEAR;
        }
        let index = y as u32 / TILE * self.tiling.across() + x as u32 / TILE;
        self.tile(index).map_or(CLEAR, |tile| tile[place_in_tile(x, y)])
    }

    pub fn set_pixel(&mut self, x: i32, y: i32, pixel: Pixel) {
        let index = y as u32 / TILE * self.tiling.across() + x as u32 / TILE;
        self.tile_mut(index)[place_in_tile(x, y)] = pixel;
    }

    pub fn changed_tiles(&self, other: &Raster) -> Vec<u32> {
        let lost = other.tiles.keys().filter(|index| !self.tiles.contains_key(index)).copied();
        let differs =
            |(index, tile): &(&u32, &Arc<Tile>)| other.tiles.get(index).is_none_or(|theirs| !Arc::ptr_eq(tile, theirs));
        self.tiles.iter().filter(differs).map(|(index, _)| *index).chain(lost).collect()
    }

    pub fn moved_onto(&self, tiling: Tiling, by: (i32, i32)) -> Raster {
        let mut moved = Raster::new(tiling.width, tiling.height);
        let whole = tiling.whole();
        for (index, tile) in self.tiles() {
            let area = self.tiling.area(index);
            for y in area.top..area.bottom {
                for x in area.left..area.right {
                    let pixel = tile[place_in_tile(x, y)];
                    let (to_x, to_y) = (x + by.0, y + by.1);
                    if pixel != CLEAR && to_x >= 0 && to_y >= 0 && to_x < whole.right && to_y < whole.bottom {
                        moved.set_pixel(to_x, to_y, pixel);
                    }
                }
            }
        }
        moved
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Pixel>,
}

impl Flat {
    pub fn new(width: u32, height: u32, pixel: Pixel) -> Flat {
        Flat { width, height, pixels: vec![pixel; width as usize * height as usize] }
    }

    pub fn put_tile(&mut self, area: &Area, tile: &Tile) {
        let length = (area.right - area.left) as usize;
        for y in area.top..area.bottom {
            let to = y as usize * self.width as usize + area.left as usize;
            let from = place_in_tile(area.left, y);
            self.pixels[to..to + length].copy_from_slice(&tile[from..from + length]);
        }
    }

    #[cfg(test)]
    pub fn pixel(&self, x: u32, y: u32) -> Pixel {
        self.pixels[(y * self.width + x) as usize]
    }
}
