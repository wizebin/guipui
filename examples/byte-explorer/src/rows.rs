use std::ops::Range;

use guipui::geometry::{Point, Size};

pub const ROW: f32 = 22.0;
pub const FONT_SIZE: f32 = 13.0;
/// How wide each letter of JetBrains Mono is.
pub const LETTER: f32 = FONT_SIZE * 0.6;
/// Empty room at each edge of a side.
pub const EDGE: f32 = 12.0;
const SMALLEST_BAND: f32 = 10.0;

/// Which rows show. The place is a whole row and how far into it, so it's exact in a file of any size.
#[derive(Clone, Debug)]
pub struct Rows {
    pub top: u64,
    pub into: f32,
    pub across: f32,
    pub per_row: u64,
    length: u64,
    room: Size,
    wide: f32,
}

impl Default for Rows {
    fn default() -> Rows {
        Rows { top: 0, into: 0.0, across: 0.0, per_row: 16, length: 0, room: Size::ZERO, wide: 0.0 }
    }
}

/// How many letters into a side a byte is. There's a gap after each eight, but not in plain text.
pub fn letters_to(place: u64, columns: usize) -> usize {
    let gaps = if columns > 1 { place / 8 } else { 0 };
    (place as usize) * columns + gaps as usize
}

pub fn side_width(per_row: u64, columns: usize) -> f32 {
    letters_to(per_row, columns) as f32 * LETTER + EDGE * 2.0
}

pub fn offset_digits(length: u64) -> usize {
    let digits = (u64::BITS - length.leading_zeros()).div_ceil(4) as usize;
    digits.next_multiple_of(2).max(8)
}

pub fn offset_width(length: u64) -> f32 {
    offset_digits(length) as f32 * LETTER + EDGE * 2.0
}

impl Rows {
    pub fn fit(&mut self, room: Size, length: u64, per_row: Option<u64>, columns: [usize; 2]) {
        let sides = |per_row: u64| -> f32 {
            columns.iter().filter(|columns| **columns > 0).map(|columns| side_width(per_row, *columns)).sum()
        };
        let wide = |per_row: u64| offset_width(length) + sides(per_row);
        let fits = [64, 32, 16].into_iter().find(|per_row| wide(*per_row) <= room.width).unwrap_or(8);
        let first = self.top * self.per_row;
        self.per_row = per_row.unwrap_or(fits);
        self.top = first / self.per_row;
        (self.length, self.room, self.wide) = (length, room, wide(self.per_row));
        self.scroll(0.0);
        self.slide(0.0);
    }

    pub fn count(&self) -> u64 {
        self.length.div_ceil(self.per_row).max(1)
    }

    /// The bytes on rows that show, even in part.
    pub fn in_view(&self) -> Range<u64> {
        let rows = ((self.room.height + self.into) / ROW).ceil() as u64;
        let end = self.top.saturating_add(rows).min(self.count());
        self.top * self.per_row..(end.saturating_mul(self.per_row)).min(self.length)
    }

    pub fn page(&self) -> u64 {
        ((self.room.height / ROW) as u64).saturating_sub(1).max(1)
    }

    /// The furthest it goes, with the last row at the bottom.
    fn furthest(&self) -> (u64, f32) {
        let rows = (self.room.height / ROW).ceil().max(1.0);
        let over = rows * ROW - self.room.height;
        match self.count().checked_sub(rows as u64) {
            Some(top) if self.room.height > 0.0 => (top, over),
            _ => (0, 0.0),
        }
    }

    pub fn scroll(&mut self, by: f32) {
        let into = self.into + by;
        let rows = (into / ROW).floor();
        self.into = (into - rows * ROW).max(0.0);
        if rows < 0.0 {
            match self.top.checked_sub(-rows as u64) {
                Some(top) => self.top = top,
                None => (self.top, self.into) = (0, 0.0),
            }
        } else {
            self.top = self.top.saturating_add(rows as u64);
        }
        let (top, into) = self.furthest();
        if self.top > top || (self.top == top && self.into > into) {
            (self.top, self.into) = (top, into);
        }
    }

    pub fn slide(&mut self, by: f32) {
        self.across = (self.across + by).clamp(0.0, (self.wide - self.room.width).max(0.0));
    }

    /// Moves no further than it takes to show a byte whole.
    pub fn reveal(&mut self, at: u64) {
        let row = at / self.per_row;
        if row <= self.top {
            (self.top, self.into) = (row, 0.0);
            return self.scroll(0.0);
        }
        let below = (row - self.top + 1).min(1 << 20) as f32 * ROW - self.into - self.room.height;
        if below > 0.0 {
            let whole = (self.room.height / ROW).ceil().max(1.0);
            self.top = (row + 1).saturating_sub(whole as u64);
            self.into = whole * ROW - self.room.height;
            self.scroll(0.0);
        }
    }

    /// Leaves the view alone if the byte shows already, or else puts it a third of the way down.
    pub fn center(&mut self, at: u64) {
        let row = at / self.per_row;
        if row > self.top && row + 1 < self.top + self.page() {
            return;
        }
        self.top = row.saturating_sub(self.page() / 3);
        self.into = 0.0;
        self.scroll(0.0);
    }

    /// How far above or below what's shown this is, or zero.
    pub fn beyond(&self, y: f32) -> f32 {
        if y < 0.0 { y } else { (y - self.room.height).max(0.0) }
    }

    /// The byte nearest to a point on a side.
    pub fn under(&self, local: Point, columns: usize) -> u64 {
        let y = local.y.clamp(0.0, (self.room.height - 1.0).max(0.0)) + self.into;
        let row = (self.top + (y / ROW) as u64).min(self.count() - 1);
        let letters = ((local.x - EDGE) / LETTER).max(0.0) as usize;
        let place = (1..self.per_row).take_while(|place| letters_to(*place, columns) <= letters).last().unwrap_or(0);
        (row * self.per_row + place).min(self.length.saturating_sub(1))
    }

    /// Where on a strip of some height the view is, and how tall.
    pub fn band(&self, height: f32) -> (f32, f32) {
        let tall = (self.view_share().min(1.0) as f32 * height).max(SMALLEST_BAND);
        let top = self.top_share() as f32 * height;
        (top.min(height - tall).max(0.0), tall.min(height))
    }

    fn at(&self) -> f64 {
        self.top as f64 + f64::from(self.into / ROW)
    }

    /// Where the top of the view is, as a share of the whole file.
    pub fn top_share(&self) -> f64 {
        self.at() / self.count() as f64
    }

    pub fn view_share(&self) -> f64 {
        f64::from(self.room.height / ROW) / self.count() as f64
    }

    fn furthest_at(&self) -> f64 {
        let (furthest, into) = self.furthest();
        furthest as f64 + f64::from(into / ROW)
    }

    /// How much of the way there is to scroll has been, from 0 to 1.
    pub fn scrolled(&self) -> f32 {
        let all = self.furthest_at();
        if all > 0.0 { (self.at() / all) as f32 } else { 0.0 }
    }

    pub fn scroll_to(&mut self, share: f64) {
        self.place_at(share.clamp(0.0, 1.0) * self.furthest_at());
    }

    pub fn start_at(&mut self, share: f64) {
        self.place_at(share.clamp(0.0, 1.0) * self.count() as f64);
    }

    fn place_at(&mut self, row: f64) {
        self.top = row as u64;
        self.into = (row.fract() * f64::from(ROW)) as f32;
        self.scroll(0.0);
    }
}

#[cfg(test)]
mod tests;
