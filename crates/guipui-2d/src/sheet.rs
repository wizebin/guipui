//! Pictures with many smaller ones in them, and drawing one of those.

use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use glam::Vec2;
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::brought::Brought;
use guipui::paint::image::Pixmap;

use crate::frame::{Draw, Frame};
use crate::vertex::{ADDS, EDGED, PICTURE, SMOOTH, UPRIGHT, Vertex, bytes};

const RATE: f32 = 10.0;
/// More than these and all of a sheet is sent again.
const MOST_PARTS: usize = 256;
/// What's shown for a picture that couldn't be read.
const MISSING: [[u8; 4]; 2] = [[255, 0, 255, 255], [0, 0, 0, 255]];

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub(crate) struct Pixels {
    pub id: u64,
    pub wide: u32,
    pub tall: u32,
    pub texels: Texels,
    /// Changes whenever a part of it is written.
    pub wrote: Brought,
}

#[derive(Debug)]
pub(crate) enum Texels {
    Read(Mutex<Written>),
    /// Drawn on the GPU by something else.
    Shown(Brought),
}

/// A picture and the parts of it that were written since it was read.
#[derive(Debug)]
pub(crate) struct Written {
    pub pixmap: Pixmap,
    /// Left, top, width and height.
    pub parts: Vec<[u32; 4]>,
    /// How many before those are no longer known.
    pub forgotten: usize,
}

impl Pixels {
    pub fn written(&self) -> Option<MutexGuard<'_, Written>> {
        match &self.texels {
            Texels::Read(written) => Some(written.lock().unwrap_or_else(PoisonError::into_inner)),
            Texels::Shown(_) => None,
        }
    }

    pub fn shown(&self) -> Option<&Brought> {
        match &self.texels {
            Texels::Shown(brought) => Some(brought),
            Texels::Read(_) => None,
        }
    }
}

/// A picture, usually with many smaller ones in rows and columns. Keep it: one that's read again is sent to the GPU again.
#[derive(Clone, Debug)]
pub struct Sheet {
    pixels: Arc<Pixels>,
    cell: (u32, u32),
    per_unit: f32,
    smooth: bool,
}

impl Sheet {
    /// From the bytes of a PNG, or any other kind guipui reads, with cells this many pixels across and down. If it can't be
    /// read the log says why, and it's pink and black squares. `try_read` is for pictures that aren't yours.
    pub fn read(bytes: &[u8], cell: u32) -> Sheet {
        Sheet::try_read(bytes, cell).unwrap_or_else(|why| {
            log::error!("A sheet couldn't be read: {why}");
            let side = cell.clamp(2, 1024);
            let squares =
                (0..side * side).flat_map(|at| MISSING[((at % side * 2 / side + at / side * 2 / side) % 2) as usize]);
            Sheet::new(Pixmap::picture(side, side, squares.collect()), side)
        })
    }

    pub fn try_read(bytes: &[u8], cell: u32) -> io::Result<Sheet> {
        Ok(Sheet::new(Pixmap::decode(bytes)?, cell))
    }

    pub fn new(pixmap: Pixmap, cell: u32) -> Sheet {
        let size = (pixmap.width, pixmap.height);
        let pixmap = if pixmap.premultiplied { pixmap.to_straight() } else { pixmap };
        let written = Written { pixmap, parts: Vec::new(), forgotten: 0 };
        Sheet::of(size, (cell.max(1), cell.max(1)), Texels::Read(Mutex::new(written)))
    }

    /// What something else draws, as a picture this many pixels wide and tall: a `Scene`, a model, or anything of
    /// `guipui_wgpu::draws`. So a screen in a scene can show another one, and be turned, tinted and lit like any sprite. It's
    /// kept up with what it shows. It's smooth, and one cell.
    pub fn shown(what: impl Into<Brought>, wide: u32, tall: u32) -> Sheet {
        let size = (wide.max(1), tall.max(1));
        Sheet::of(size, size, Texels::Shown(what.into())).smooth()
    }

    fn of((wide, tall): (u32, u32), cell: (u32, u32), texels: Texels) -> Sheet {
        let pixels =
            Arc::new(Pixels { id: NEXT.fetch_add(1, Ordering::Relaxed), wide, tall, texels, wrote: Brought::new(()) });
        Sheet { pixels, cell, per_unit: 1.0, smooth: false }
    }

    pub(crate) fn pixels(&self) -> &Arc<Pixels> {
        &self.pixels
    }

    /// Puts another picture in place of a part of it, from this corner, in every copy of the sheet, and has
    /// whatever shows it drawn again. What would be outside of it is left out, and nothing comes of it for one that's `shown`.
    pub fn write(&self, x: u32, y: u32, picture: &Pixmap) {
        let Some(mut written) = self.pixels.written() else { return };
        let (wide, tall) = (self.pixels.wide, self.pixels.tall);
        let width = picture.width.min(wide.saturating_sub(x));
        let height = picture.height.min(tall.saturating_sub(y));
        if width == 0 || height == 0 {
            return;
        }
        let straight = picture.to_straight();
        for row in 0..height {
            let (from, to) = ((row * picture.width * 4) as usize, (((y + row) * wide + x) * 4) as usize);
            let long = (width * 4) as usize;
            written.pixmap.data[to..to + long].copy_from_slice(&straight.data[from..from + long]);
        }
        written.parts.push([x, y, width, height]);
        if written.parts.len() > MOST_PARTS {
            written.forgotten += written.parts.len();
            written.parts.clear();
        }
        drop(written);
        self.pixels.wrote.changed();
    }

    /// For cells that aren't square.
    pub fn cells(self, wide: u32, tall: u32) -> Sheet {
        Sheet { cell: (wide.max(1), tall.max(1)), ..self }
    }

    /// How many of its pixels are as long as a unit, where that isn't 1: with 16, a cell of 32 is 2 units wide.
    pub fn per_unit(self, pixels: f32) -> Sheet {
        Sheet { per_unit: pixels.max(f32::MIN_POSITIVE), ..self }
    }

    /// For what's painted or photographed. Without it every pixel stays sharp, however large it's drawn.
    pub fn smooth(self) -> Sheet {
        Sheet { smooth: true, ..self }
    }

    pub fn cell(&self, column: u32, row: u32) -> Cell {
        let (wide, tall) = self.cell;
        self.part(column * wide, row * tall, wide, tall)
    }

    /// Any part of it, in its pixels.
    pub fn part(&self, x: u32, y: u32, wide: u32, tall: u32) -> Cell {
        let area = [x, y, x + wide, y + tall].map(|side| side as f32);
        Cell { pixels: self.pixels.clone(), area, per_unit: self.per_unit, smooth: self.smooth }
    }

    pub fn whole(&self) -> Cell {
        self.part(0, 0, self.pixels.wide, self.pixels.tall)
    }

    /// The cells of a row from the left, without the empty ones at its end.
    pub fn row(&self, row: u32) -> Frames {
        let count = self.pixels.wide / self.cell.0;
        let filled = (0..count).rev().find(|column| !self.is_empty(*column, row)).map_or(0, |last| last + 1);
        Frames::new((0..filled.max(1)).map(|column| self.cell(column, row)))
    }

    fn is_empty(&self, column: u32, row: u32) -> bool {
        let Some(written) = self.pixels.written() else { return false };
        let ((wide, tall), pixmap) = (self.cell, &written.pixmap);
        let (left, top) = (column * wide, row * tall);
        (top..(top + tall).min(pixmap.height)).all(|y| (left..left + wide).all(|x| pixmap.pixel(x, y)[3] == 0))
    }
}

/// One picture out of a `Sheet`.
#[derive(Clone, Debug)]
pub struct Cell {
    pub(crate) pixels: Arc<Pixels>,
    /// Left, top, right and bottom.
    area: [f32; 4],
    per_unit: f32,
    smooth: bool,
}

impl PartialEq for Cell {
    fn eq(&self, other: &Cell) -> bool {
        let look = |cell: &Cell| (cell.pixels.id, cell.area, cell.per_unit, cell.smooth);
        look(self) == look(other)
    }
}

impl Cell {
    /// In units.
    pub fn size(&self) -> Point {
        let [left, top, right, bottom] = self.area;
        Point::new(right - left, bottom - top) * (1.0 / self.per_unit)
    }
}

/// Cells to show one after another.
#[derive(Clone, Debug)]
pub struct Frames {
    cells: Vec<Cell>,
    rate: f32,
    once: bool,
}

impl Frames {
    /// Ten a second, over and over. There has to be at least one.
    #[track_caller]
    pub fn new(cells: impl IntoIterator<Item = Cell>) -> Frames {
        let cells: Vec<Cell> = cells.into_iter().collect();
        assert!(!cells.is_empty(), "frames need a cell to show");
        Frames { cells, rate: RATE, once: false }
    }

    pub fn per_second(self, rate: f32) -> Frames {
        Frames { rate, ..self }
    }

    /// As fast as has all of them take this many seconds.
    pub fn lasting(self, seconds: f32) -> Frames {
        let rate = self.cells.len() as f32 / seconds.max(f32::MIN_POSITIVE);
        self.per_second(rate)
    }

    /// Stays at the last.
    pub fn once(self) -> Frames {
        Frames { once: true, ..self }
    }

    /// How long all of them take, in seconds.
    pub fn seconds(&self) -> f32 {
        self.cells.len() as f32 / self.rate
    }

    /// The one to show this many seconds after the first.
    pub fn at(&self, seconds: f32) -> &Cell {
        let (at, count) = ((seconds * self.rate).floor() as i64, self.cells.len() as i64);
        let at = if self.once { at.clamp(0, count - 1) } else { at.rem_euclid(count) };
        &self.cells[at as usize]
    }
}

/// A cell at a place, to give to `frame.draw`.
#[derive(Clone, Debug)]
pub struct Sprite {
    cell: Cell,
    place: Vec2,
    size: Vec2,
    standing: bool,
    turn: f32,
    flipped: bool,
    tint: Color,
    wash: Color,
    adds: bool,
}

/// With its middle there, and as large as its picture.
pub fn sprite(cell: &Cell, place: impl Into<Point>) -> Sprite {
    Sprite {
        place: place.into().into(),
        size: cell.size().into(),
        cell: cell.clone(),
        standing: false,
        turn: 0.0,
        flipped: false,
        tint: Color::WHITE,
        wash: Color::TRANSPARENT,
        adds: false,
    }
}

impl Sprite {
    /// Has the middle of its bottom edge at its place, and turns round that.
    pub fn standing(self) -> Sprite {
        Sprite { standing: true, ..self }
    }

    /// This many times as large as it was.
    pub fn scaled(self, by: f32) -> Sprite {
        self.stretched(by, by)
    }

    pub fn stretched(self, across: f32, down: f32) -> Sprite {
        Sprite { size: self.size * Vec2::new(across, down), ..self }
    }

    /// In units, whatever its picture's size.
    pub fn sized(self, wide: f32, tall: f32) -> Sprite {
        Sprite { size: Vec2::new(wide, tall), ..self }
    }

    /// In radians, from where x goes towards where y goes: clockwise, unless the camera has y going up.
    pub fn turned(self, angle: f32) -> Sprite {
        Sprite { turn: angle, ..self }
    }

    /// Left and right are the other way round.
    pub fn flipped(self, flipped: bool) -> Sprite {
        Sprite { flipped, ..self }
    }

    /// Its colours times this one.
    pub fn tinted(self, tint: Color) -> Sprite {
        Sprite { tint: Color { alpha: tint.alpha * self.tint.alpha, ..tint }, ..self }
    }

    /// Turned towards a colour, by as much as that is opaque, as white for a moment when it's hit.
    pub fn washed(self, wash: Color) -> Sprite {
        Sprite { wash, ..self }
    }

    pub fn opacity(self, opacity: f32) -> Sprite {
        Sprite { tint: self.tint.with_alpha(self.tint.alpha * opacity), ..self }
    }

    /// Makes what's behind it brighter and never darker, as fire and sparks do.
    pub fn adds(self) -> Sprite {
        Sprite { adds: true, ..self }
    }
}

impl Draw for Sprite {
    fn draw(&self, frame: &mut Frame) {
        let (sin, cos) = self.turn.sin_cos();
        let half = self.size * 0.5;
        let (top, bottom) = if self.standing { (-self.size.y, 0.0) } else { (-half.y, half.y) };
        let [mut left_at, top_at, mut right_at, bottom_at] = self.cell.area;
        if self.flipped {
            (left_at, right_at) = (right_at, left_at);
        }
        let kind = PICTURE
            + if self.adds { ADDS } else { 0 }
            + match (self.cell.smooth, self.turn == 0.0) {
                (true, true) => SMOOTH,
                (true, false) => SMOOTH + EDGED,
                (false, true) => UPRIGHT,
                (false, false) => 0,
            };
        let (color, wash) = (bytes(self.tint), bytes(self.wash));
        // How far down is kept apart, as only the camera it's drawn with knows which way that is.
        let corner = |across: f32, down: f32, at: [f32; 2]| Vertex {
            place: [self.place.x + across * cos, self.place.y + across * sin],
            offset: [-down * sin, down * cos],
            at,
            shape: self.cell.area,
            color,
            wash,
            kind,
        };
        let corners = [
            corner(-half.x, top, [left_at, top_at]),
            corner(half.x, top, [right_at, top_at]),
            corner(half.x, bottom, [right_at, bottom_at]),
            corner(-half.x, bottom, [left_at, bottom_at]),
        ];
        frame.quad(Some(&self.cell.pixels), corners);
    }
}

#[cfg(test)]
mod tests {
    use guipui::geometry::Point;
    use guipui::paint::image::Pixmap;

    use super::Sheet;

    fn sheet() -> Sheet {
        let mut data = vec![0; 8 * 4 * 4];
        // Something in the second of four cells, and nothing after it.
        data[(8 + 3) * 4 + 3] = 255;
        Sheet::new(Pixmap::picture(8, 4, data), 2)
    }

    #[test]
    fn a_row_ends_with_the_last_cell_that_has_something_in_it() {
        assert_eq!((sheet().row(0).seconds(), sheet().row(1).seconds()), (0.2, 0.1));
    }

    #[test]
    fn frames_go_round_or_stay_at_the_last() {
        let frames = sheet().row(0);
        let left = |seconds| frames.at(seconds).area[0];
        assert_eq!([left(0.0), left(0.15), left(0.2), left(-0.05)], [0.0, 2.0, 0.0, 2.0]);
        assert_eq!(frames.clone().once().at(9.0).area[0], 2.0);
    }

    #[test]
    fn what_cannot_be_read_is_shown_to_be_missing() {
        let missing = Sheet::read(b"not a picture", 16);
        assert_eq!(missing.per_unit(8.0).cell(0, 0).size(), Point::new(2.0, 2.0));
        assert!(Sheet::try_read(b"not a picture", 16).is_err());
    }
}
