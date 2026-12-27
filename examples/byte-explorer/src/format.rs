use std::fmt::Write;
use std::ops::Range;

use crate::format::Endian::{Big, Little};
use crate::format::Number::{
    Float32, Float64, Signed8, Signed16, Signed32, Signed64, Unsigned16, Unsigned32, Unsigned64,
};
use crate::highlight::{Highlight, top_at};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    Little,
    Big,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    Signed8,
    Unsigned16,
    Signed16,
    Unsigned32,
    Signed32,
    Unsigned64,
    Signed64,
    Float32,
    Float64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Hex,
    Text,
    Binary,
    Decimal,
    Octal,
    Base64,
    Number(Number, Endian),
}

const NAMES: [(Format, &str, &str); 23] = [
    (Format::Hex, "hex", "Hex"),
    (Format::Text, "text", "Text (ASCII)"),
    (Format::Binary, "binary", "Binary"),
    (Format::Decimal, "decimal", "Decimal (unsigned 8 bit)"),
    (Format::Number(Signed8, Little), "i8", "Signed 8 bit"),
    (Format::Octal, "octal", "Octal"),
    (Format::Base64, "base64", "Base64"),
    (Format::Number(Unsigned16, Little), "u16le", "Unsigned 16 bit, little endian"),
    (Format::Number(Unsigned16, Big), "u16be", "Unsigned 16 bit, big endian"),
    (Format::Number(Signed16, Little), "i16le", "Signed 16 bit, little endian"),
    (Format::Number(Signed16, Big), "i16be", "Signed 16 bit, big endian"),
    (Format::Number(Unsigned32, Little), "u32le", "Unsigned 32 bit, little endian"),
    (Format::Number(Unsigned32, Big), "u32be", "Unsigned 32 bit, big endian"),
    (Format::Number(Signed32, Little), "i32le", "Signed 32 bit, little endian"),
    (Format::Number(Signed32, Big), "i32be", "Signed 32 bit, big endian"),
    (Format::Number(Unsigned64, Little), "u64le", "Unsigned 64 bit, little endian"),
    (Format::Number(Unsigned64, Big), "u64be", "Unsigned 64 bit, big endian"),
    (Format::Number(Signed64, Little), "i64le", "Signed 64 bit, little endian"),
    (Format::Number(Signed64, Big), "i64be", "Signed 64 bit, big endian"),
    (Format::Number(Float32, Little), "f32le", "Float 32 bit, little endian"),
    (Format::Number(Float32, Big), "f32be", "Float 32 bit, big endian"),
    (Format::Number(Float64, Little), "f64le", "Float 64 bit, little endian"),
    (Format::Number(Float64, Big), "f64be", "Float 64 bit, big endian"),
];

impl Format {
    pub fn all() -> impl Iterator<Item = Format> {
        NAMES.iter().map(|(format, ..)| *format)
    }

    pub fn at(place: usize) -> Format {
        NAMES.get(place).map_or(Format::Hex, |(format, ..)| *format)
    }

    pub fn place(self) -> usize {
        NAMES.iter().position(|(format, ..)| *format == self).unwrap_or(0)
    }

    pub fn title(self) -> &'static str {
        NAMES[self.place()].2
    }

    /// What it's called in a saved file, so these stay the same.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn code(self) -> &'static str {
        NAMES[self.place()].1
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn coded(code: &str) -> Option<Format> {
        NAMES.iter().find(|(_, own, _)| *own == code).map(|(format, ..)| *format)
    }

    /// How many bytes make one value.
    pub fn unit(self) -> usize {
        match self {
            Format::Base64 => 3,
            Format::Number(number, _) => number.bytes(),
            _ => 1,
        }
    }

    /// How many letters wide each byte is, with room between one value and the next.
    pub fn columns(self) -> usize {
        match self {
            Format::Text => 1,
            Format::Base64 => 2,
            Format::Hex => 3,
            Format::Binary => 9,
            Format::Decimal | Format::Octal => 4,
            Format::Number(Signed8, _) => 5,
            Format::Number(Signed16, _) => 4,
            Format::Number(..) => 3,
        }
    }

    pub fn is_typed(self) -> bool {
        matches!(self, Format::Hex | Format::Text)
    }

    /// One value, from as many bytes as `unit` says.
    pub fn words(self, bytes: &[u8]) -> String {
        match self {
            Format::Hex => format!("{:02X}", bytes[0]),
            Format::Text => letter(bytes[0]).to_string(),
            Format::Binary => format!("{:08b}", bytes[0]),
            Format::Decimal => bytes[0].to_string(),
            Format::Octal => format!("{:03o}", bytes[0]),
            Format::Base64 => base64(bytes),
            Format::Number(number, endian) => number.words(bytes, endian),
        }
    }

    /// Many values one after another, for copying. What's left over at the end is in hex.
    pub fn many(self, bytes: &[u8]) -> String {
        match self {
            Format::Text => String::from_utf8_lossy(bytes).into_owned(),
            Format::Base64 => base64(bytes),
            _ => {
                let whole = bytes.chunks_exact(self.unit());
                let rest = whole.remainder();
                let mut words = String::with_capacity(bytes.len() * self.columns());
                for value in whole.map(|unit| self.words(unit)).chain(rest.iter().map(|byte| format!("{byte:02X}"))) {
                    if !words.is_empty() {
                        words.push(' ');
                    }
                    words.push_str(&value);
                }
                words
            }
        }
    }
}

pub fn letter(byte: u8) -> char {
    if byte == b' ' || byte.is_ascii_graphic() { byte as char } else { '·' }
}

impl Number {
    pub const ALL: [Number; 9] =
        [Signed8, Unsigned16, Signed16, Unsigned32, Signed32, Unsigned64, Signed64, Float32, Float64];

    pub fn bytes(self) -> usize {
        match self {
            Signed8 => 1,
            Unsigned16 | Signed16 => 2,
            Unsigned32 | Signed32 | Float32 => 4,
            Unsigned64 | Signed64 | Float64 => 8,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Signed8 => "Signed 8 bit",
            Unsigned16 => "Unsigned 16 bit",
            Signed16 => "Signed 16 bit",
            Unsigned32 => "Unsigned 32 bit",
            Signed32 => "Signed 32 bit",
            Unsigned64 => "Unsigned 64 bit",
            Signed64 => "Signed 64 bit",
            Float32 => "Float 32 bit",
            Float64 => "Float 64 bit",
        }
    }

    pub fn words(self, bytes: &[u8], endian: Endian) -> String {
        let size = self.bytes();
        let mut wide = [0; 8];
        wide[..size].copy_from_slice(&bytes[..size]);
        if endian == Big {
            wide[..size].reverse();
        }
        let bits = u64::from_le_bytes(wide);
        match self {
            Signed8 => (bits as i8).to_string(),
            Signed16 => (bits as i16).to_string(),
            Signed32 => (bits as i32).to_string(),
            Signed64 => (bits as i64).to_string(),
            Unsigned16 | Unsigned32 | Unsigned64 => bits.to_string(),
            Float32 => {
                let value = f32::from_bits(bits as u32);
                fitting([format!("{value}"), format!("{value:e}"), format!("{value:.4e}")], 11)
            }
            Float64 => {
                let value = f64::from_bits(bits);
                fitting([format!("{value}"), format!("{value:e}"), format!("{value:.14e}")], 23)
            }
        }
    }
}

fn fitting(ways: [String; 3], most: usize) -> String {
    let place = ways.iter().position(|words| words.len() <= most).unwrap_or(2);
    ways.into_iter().nth(place).unwrap_or_default()
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(bytes: &[u8]) -> String {
    let mut words = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let bits = group.iter().fold(0u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - group.len()));
        for place in 0..4 {
            if place <= group.len() {
                words.push(BASE64[(bits >> (18 - 6 * place)) as usize & 63] as char);
            } else {
                words.push('=');
            }
        }
    }
    words
}

/// Part of a file that has been read, enough for what's shown and a little round it.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    pub start: u64,
    pub bytes: Vec<u8>,
    pub length: u64,
}

impl Stretch {
    pub fn get(&self, range: Range<u64>) -> Option<&[u8]> {
        let start = usize::try_from(range.start.checked_sub(self.start)?).ok()?;
        let end = usize::try_from(range.end.checked_sub(self.start)?).ok()?;
        self.bytes.get(start..end)
    }
}

/// What's shown for some bytes that are beside each other on a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub range: Range<u64>,
    pub words: String,
    pub faint: bool,
    pub from_right: bool,
}

/// The values on a row. Each highlight's own format is used inside it, counting from where it starts.
pub fn cells(stretch: &Stretch, row: Range<u64>, format: Format, highlights: &[Highlight]) -> Vec<Cell> {
    let end = row.end.min(stretch.length);
    let mut cells = Vec::new();
    let mut at = row.start;
    while at < end {
        let top = top_at(highlights, at);
        let (format, first, limit) = match top.map(|place| &highlights[place]) {
            Some(it) => (it.format, it.start, it.end.min(stretch.length)),
            None => (format, 0, stretch.length),
        };
        let unit = format.unit() as u64;
        let from = first + (at - first) / unit * unit;
        let to = from.saturating_add(unit);
        let mut stop = at + 1;
        while stop < to.min(end).min(limit) && top_at(highlights, stop) == top {
            stop += 1;
        }
        part(stretch, format, from..to, at..stop, limit, &mut cells);
        at = stop;
    }
    cells
}

/// Shows the `shown` part of the value that's in `whole`.
fn part(stretch: &Stretch, format: Format, whole: Range<u64>, shown: Range<u64>, limit: u64, cells: &mut Vec<Cell>) {
    let from_right = matches!(format, Format::Number(..) | Format::Decimal);
    let mut add = |range: Range<u64>, words: String, faint: bool| cells.push(Cell { range, words, faint, from_right });
    let Some(bytes) = stretch.get(whole.start..whole.end.min(limit)) else {
        return shown.for_each(|at| add(at..at + 1, "?".to_owned(), true));
    };
    let faint = bytes.iter().all(|byte| *byte == 0) || (format == Format::Text && letter(bytes[0]) == '·');
    if format == Format::Base64 && shown != whole {
        let words = base64(bytes);
        for at in shown {
            let first = [0, 2, 3][(at - whole.start) as usize];
            let last = if at + 1 == limit || first == 0 { first + 2 } else { first + 1 };
            add(at..at + 1, words[first..last.min(words.len())].to_owned(), faint);
        }
        return;
    }
    if whole.end > limit {
        for at in shown {
            add(at..at + 1, format!("{:02X}", bytes[(at - whole.start) as usize]), true);
        }
        return;
    }
    if shown == whole {
        return add(shown, format.words(bytes), faint);
    }
    let (size, all) = (shown.end - shown.start, whole.end - whole.start);
    let larger = size * 2 > all || (size * 2 == all && shown.start == whole.start);
    let words = format.words(bytes);
    let fits = words.len() < size as usize * format.columns();
    add(shown, if larger && fits { words } else { "…".to_owned() }, faint);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Meaning {
    pub name: &'static str,
    pub words: Option<String>,
}

/// What some bytes could mean. Numbers are read from the first of them, `ahead` having those and the few after.
pub fn meanings(chosen: &[u8], ahead: &[u8], endian: Endian) -> Vec<Meaning> {
    let short = |words: String| {
        if words.chars().count() > 60 { words.chars().take(59).chain(['…']).collect() } else { words }
    };
    let some = &chosen[..chosen.len().min(64)];
    let mut meanings = vec![
        Meaning { name: "Hex", words: Some(short(Format::Hex.many(some))) },
        Meaning { name: "Binary", words: Some(short(Format::Binary.many(some))) },
        Meaning { name: "Octal", words: Some(short(Format::Octal.many(some))) },
        Meaning { name: "Unsigned 8 bit", words: ahead.first().map(u8::to_string) },
    ];
    for number in Number::ALL {
        let words = ahead.get(..number.bytes()).map(|bytes| number.words(bytes, endian));
        meanings.push(Meaning { name: number.title(), words });
    }
    let cut = chosen.len() > some.len();
    meanings.push(Meaning { name: "UTF-8 text", words: utf8(some, cut).map(short) });
    meanings.push(Meaning { name: "UTF-16 text", words: utf16(some, endian).map(short) });
    meanings.push(Meaning { name: "Base64", words: Some(short(base64(some))) });
    meanings
}

fn plain(letters: impl Iterator<Item = char>) -> String {
    letters.map(|letter| if letter.is_control() { '·' } else { letter }).collect()
}

fn utf8(bytes: &[u8], cut: bool) -> Option<String> {
    let text = match str::from_utf8(bytes) {
        Ok(text) => text,
        Err(problem) if cut && problem.error_len().is_none() => str::from_utf8(&bytes[..problem.valid_up_to()]).ok()?,
        Err(_) => return None,
    };
    Some(plain(text.chars()))
}

fn utf16(bytes: &[u8], endian: Endian) -> Option<String> {
    if bytes.len() < 2 || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units = bytes.as_chunks().0.iter().map(|pair| match endian {
        Little => u16::from_le_bytes(*pair),
        Big => u16::from_be_bytes(*pair),
    });
    let letters: Result<Vec<char>, _> = char::decode_utf16(units).collect();
    Some(plain(letters.ok()?.into_iter()))
}

/// A few bytes in hex, for a sentence.
pub fn brief(bytes: &[u8], most: usize) -> String {
    let mut words = String::new();
    for byte in bytes.iter().take(most) {
        let _ = write!(words, "{}{byte:02X}", if words.is_empty() { "" } else { " " });
    }
    if bytes.len() > most {
        words.push_str(" …");
    }
    words
}

#[cfg(test)]
mod tests;
