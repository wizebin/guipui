use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::{Read, Write};
use std::sync::Arc;
use std::thread;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use guipui::file::File;

use crate::document::{
    Document, FASTEST, Frame, LARGEST_SIDE, LONGEST_HOLD, LONGEST_NAME, Layer, MOST_FRAMES, MOST_LAYERS,
};
use crate::raster::{CLEAR, Raster, TILE_PIXELS, Tile, Tiling, place_in_tile};
use crate::stage::{MOST_ONIONS, Onion};

pub const EXTENSION: &str = "flipbook";
const MAGIC: [u8; 8] = *b"\x89FLIP\r\n\x1a";
const VERSION: u16 = 1;
const HEADER: usize = 24;
const CHECKED_FROM: usize = 16;
/// No tile takes less, so a file can't unpack to more than 64 times its size.
const SMALLEST_TILE: usize = 256;
const LARGEST_FILE: u64 = 4 * 1024 * 1024 * 1024;

const TRANSPARENT: u8 = 1;
const LOOPING: u8 = 2;
const ONION: u8 = 4;
const VISIBLE: u8 = 1;
const LOCKED: u8 = 2;

#[derive(Clone, Debug)]
pub struct Project {
    pub document: Arc<Document>,
    pub onion: Onion,
    pub looping: bool,
    pub frame: usize,
    pub layer: usize,
}

const DAMAGED: &str = "The file is damaged.";

fn count(number: usize) -> [u8; 4] {
    (number as u32).to_le_bytes()
}

fn pack(tile: &Tile) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(tile.as_flattened()).ok();
    let mut packed = encoder.finish().unwrap_or_default();
    packed.resize(packed.len().max(SMALLEST_TILE), 0);
    packed
}

fn pack_all(tiles: &[&Arc<Tile>]) -> Vec<Vec<u8>> {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let share = tiles.len().div_ceil(cores).max(1);
    let work = |part: &[&Arc<Tile>]| part.iter().map(|tile| pack(tile)).collect::<Vec<_>>();
    if cores == 1 {
        return work(tiles);
    }
    thread::scope(|scope| {
        let running: Vec<_> = tiles.chunks(share).map(|part| scope.spawn(move || work(part))).collect();
        running.into_iter().flat_map(|worker| worker.join().unwrap_or_default()).collect()
    })
}

pub fn encode(project: &Project) -> Vec<u8> {
    let document = &project.document;
    let mut drawings: Vec<&Arc<Raster>> = Vec::new();
    let mut drawing_numbers: HashMap<*const Raster, usize> = HashMap::new();
    let mut tiles: Vec<&Arc<Tile>> = Vec::new();
    let mut tile_numbers: HashMap<&Arc<Tile>, usize> = HashMap::new();
    for cell in document.layers.iter().flat_map(|layer| &layer.cells).filter(|cell| !cell.is_blank()) {
        let Entry::Vacant(unseen) = drawing_numbers.entry(Arc::as_ptr(cell)) else { continue };
        unseen.insert(drawings.len());
        drawings.push(cell);
        for (_, tile) in cell.tiles() {
            tile_numbers.entry(tile).or_insert_with(|| {
                tiles.push(tile);
                tiles.len() - 1
            });
        }
    }

    let mut body = Vec::new();
    body.extend(document.size.width.to_le_bytes());
    body.extend(document.size.height.to_le_bytes());
    body.extend(document.rate.to_le_bytes());
    let flag = |on: bool, bit: u8| if on { bit } else { 0 };
    body.push(flag(document.transparent, TRANSPARENT) | flag(project.looping, LOOPING) | flag(project.onion.on, ONION));
    body.extend(document.paper);
    body.extend([project.onion.before, project.onion.after, project.onion.strength]);
    body.extend(count(project.frame));
    body.extend(count(project.layer));

    body.extend(count(tiles.len()));
    for packed in pack_all(&tiles) {
        body.extend((packed.len() as u16).to_le_bytes());
        body.extend(packed);
    }
    body.extend(count(drawings.len()));
    for drawing in &drawings {
        body.extend(count(drawing.tile_count()));
        for (place, tile) in drawing.tiles() {
            body.extend(place.to_le_bytes());
            body.extend(count(tile_numbers[tile]));
        }
    }
    body.extend(count(document.frames.len()));
    for frame in &document.frames {
        body.extend(frame.hold.to_le_bytes());
    }
    body.extend(count(document.layers.len()));
    for layer in &document.layers {
        body.extend([flag(layer.visible, VISIBLE) | flag(layer.locked, LOCKED), layer.opacity]);
        body.extend((layer.name.len() as u16).to_le_bytes());
        body.extend(layer.name.as_bytes());
        for cell in &layer.cells {
            body.extend(count(drawing_numbers.get(&Arc::as_ptr(cell)).map_or(0, |number| number + 1)));
        }
    }
    sealed(&body)
}

fn sealed(body: &[u8]) -> Vec<u8> {
    let length = (body.len() as u64).to_le_bytes();
    let mut check = crc32fast::Hasher::new();
    check.update(&length);
    check.update(body);
    let mut file = Vec::with_capacity(HEADER + body.len());
    file.extend(MAGIC);
    file.extend(VERSION.to_le_bytes());
    file.extend([0; 2]);
    file.extend(check.finalize().to_le_bytes());
    file.extend(length);
    file.extend(body);
    file
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let (taken, rest) = self.0.split_at_checked(length).ok_or(DAMAGED)?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const LENGTH: usize>(&mut self) -> Result<[u8; LENGTH], String> {
        self.take(LENGTH)?.try_into().map_err(|_| DAMAGED.to_owned())
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }

    fn short(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn number(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// How many of something follow. Each takes at least `each` bytes, so a count the file has no room for is refused
    /// before any memory is set aside for it.
    fn count(&mut self, each: usize) -> Result<usize, String> {
        let count = self.number()? as usize;
        match count.checked_mul(each) {
            Some(length) if length <= self.0.len() => Ok(count),
            _ => Err(DAMAGED.to_owned()),
        }
    }
}

fn ensure(sound: bool) -> Result<(), String> {
    if sound { Ok(()) } else { Err(DAMAGED.to_owned()) }
}

fn unpack(mut packed: &[u8]) -> Result<Arc<Tile>, String> {
    let mut tile = Box::new([CLEAR; TILE_PIXELS]);
    let mut decoder = DeflateDecoder::new(&mut packed);
    decoder.read_exact(tile.as_flattened_mut()).map_err(|_| DAMAGED)?;
    ensure(decoder.read(&mut [0]).is_ok_and(|more| more == 0))?;
    ensure(tile.iter().all(|[red, green, blue, alpha]| red.max(green).max(blue) <= alpha))?;
    ensure(tile.iter().any(|pixel| *pixel != CLEAR))?;
    Ok(Arc::from(tile))
}

fn extent(tile: &Tile) -> (i32, i32) {
    let side = place_in_tile(0, 1);
    let inked = tile.iter().enumerate().filter(|(_, pixel)| **pixel != CLEAR);
    inked.fold((0, 0), |(right, bottom), (at, _)| {
        (right.max((at % side) as i32 + 1), bottom.max((at / side) as i32 + 1))
    })
}

pub fn decode(file: &[u8]) -> Result<Project, String> {
    let mut reader = Reader(file);
    if reader.array() != Ok(MAGIC) {
        return Err("This isn't a flipbook file.".to_owned());
    }
    if reader.short()? > VERSION {
        return Err("The file was made by a newer version.".to_owned());
    }
    ensure(reader.short()? == 0)?;
    let check = reader.number()?;
    ensure(crc32fast::hash(file.get(CHECKED_FROM..).ok_or(DAMAGED)?) == check)?;
    let length = u64::from_le_bytes(reader.array()?);
    ensure(length == reader.0.len() as u64)?;

    let size = Tiling { width: reader.number()?, height: reader.number()? };
    ensure((1..=LARGEST_SIDE).contains(&size.width) && (1..=LARGEST_SIDE).contains(&size.height))?;
    let rate = reader.short()?;
    ensure((1..=FASTEST).contains(&rate))?;
    let flags = reader.byte()?;
    ensure(flags <= (TRANSPARENT | LOOPING | ONION))?;
    let paper = reader.array()?;
    let [before, after, strength] = reader.array()?;
    ensure(before <= MOST_ONIONS && after <= MOST_ONIONS)?;
    let (frame, layer) = (reader.number()? as usize, reader.number()? as usize);

    let tiles = (0..reader.count(2 + SMALLEST_TILE)?)
        .map(|_| {
            let length = usize::from(reader.short()?);
            ensure(length >= SMALLEST_TILE)?;
            let tile = unpack(reader.take(length)?)?;
            Ok((extent(&tile), tile))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut drawings = Vec::new();
    for _ in 0..reader.count(12)? {
        let mut drawing = Raster::new(size.width, size.height);
        let mut next = 0;
        for _ in 0..reader.count(8)? {
            let (place, number) = (reader.number()?, reader.number()? as usize);
            ensure(place >= next && place < size.count())?;
            let ((right, bottom), tile) = tiles.get(number).ok_or(DAMAGED)?;
            // Edge tiles hang over the canvas, where nothing may be drawn.
            let area = size.area(place);
            ensure(*right <= area.right - area.left && *bottom <= area.bottom - area.top)?;
            drawing.set_tile(place, tile.clone());
            next = place + 1;
        }
        ensure(!drawing.is_blank())?;
        drawings.push(Arc::new(drawing));
    }
    let blank = Arc::new(Raster::new(size.width, size.height));

    let frame_count = reader.count(2)?;
    ensure((1..=MOST_FRAMES).contains(&frame_count) && frame < frame_count)?;
    let mut frames = Vec::with_capacity(frame_count);
    for number in 0..frame_count {
        let hold = reader.short()?;
        ensure((1..=LONGEST_HOLD).contains(&hold))?;
        frames.push(Frame { id: number as u64, hold });
    }
    let layer_count = reader.count(4 + frame_count * 4)?;
    ensure((1..=MOST_LAYERS).contains(&layer_count) && layer < layer_count)?;
    let mut layers = Vec::with_capacity(layer_count);
    for number in 0..layer_count {
        let (flags, opacity) = (reader.byte()?, reader.byte()?);
        ensure(flags <= (VISIBLE | LOCKED))?;
        let name_length = usize::from(reader.short()?);
        let name = std::str::from_utf8(reader.take(name_length)?).map_err(|_| DAMAGED)?;
        ensure(name.chars().count() <= LONGEST_NAME && !name.chars().any(char::is_control))?;
        let mut cells = Vec::with_capacity(frame_count);
        for _ in 0..frame_count {
            cells.push(match reader.number()? as usize {
                0 => blank.clone(),
                drawing => drawings.get(drawing - 1).ok_or(DAMAGED)?.clone(),
            });
        }
        layers.push(Arc::new(Layer {
            id: (frame_count + number) as u64,
            name: name.to_owned(),
            visible: flags & VISIBLE != 0,
            locked: flags & LOCKED != 0,
            opacity,
            cells,
        }));
    }
    ensure(reader.0.is_empty())?;
    let next_id = (frame_count + layer_count) as u64;
    let transparent = flags & TRANSPARENT != 0;
    Ok(Project {
        document: Arc::new(Document { size, rate, paper, transparent, layers, frames, next_id }),
        onion: Onion { on: flags & ONION != 0, before, after, strength },
        looping: flags & LOOPING != 0,
        frame,
        layer,
    })
}

pub fn load(file: &File) -> Result<Project, String> {
    if file.size().is_some_and(|size| size > LARGEST_FILE) {
        return Err("The file is too big to open.".to_owned());
    }
    decode(&file.read().map_err(|error| error.to_string())?)
}
