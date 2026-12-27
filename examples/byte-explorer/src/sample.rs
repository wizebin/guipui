use std::f32::consts::TAU;

use crate::format::{Endian, Format, Number, base64};
use crate::highlight::{Highlight, Tint};

const POEM: &str = "Every file is only bytes, one after another.\n\
What they mean is up to whoever reads them.\n\n\
Drag over a few to see what they could be. Press Highlight to give them a colour, a name and a format of their own.\n\
Type over them, and nothing is written until you save.\n\n";

pub const NAME: &str = "sample.bin";

struct Builder {
    bytes: Vec<u8>,
    highlights: Vec<Highlight>,
}

impl Builder {
    fn add(&mut self, name: &str, tint: Tint, format: Format, bytes: &[u8]) {
        let start = self.bytes.len() as u64;
        self.bytes.extend(bytes);
        let (id, end) = (self.highlights.len() as u64 + 1, self.bytes.len() as u64);
        self.highlights.push(Highlight { id, start, end, tint, format, name: name.to_owned() });
    }

    fn pad(&mut self, to: usize) {
        self.bytes.resize(self.bytes.len().next_multiple_of(to), 0);
    }
}

/// A made-up file with a bit of everything in it, and highlights that say what's where.
pub fn sample() -> (Vec<u8>, Vec<Highlight>) {
    let mut file = Builder { bytes: Vec::new(), highlights: Vec::new() };
    let little = |number| Format::Number(number, Endian::Little);
    file.add("Magic word", Tint::Red, Format::Text, b"BYTES\r\n\x1A");
    file.add("Version", Tint::Orange, little(Number::Unsigned16), &[1, 0, 4, 0]);
    file.add("Flags", Tint::Yellow, Format::Hex, &[0b1010_0101]);
    file.pad(16);
    let sizes: Vec<u8> = [2048u32, 16384, 16384, 8192].iter().flat_map(|size| size.to_le_bytes()).collect();
    file.add("Section sizes", Tint::Teal, little(Number::Unsigned32), &sizes);
    let numbers: Vec<u8> = [3.25f32, -0.5, 1013.25, 6.02e23].iter().flat_map(|value| value.to_le_bytes()).collect();
    file.add("Measurements", Tint::Violet, little(Number::Float32), &numbers);
    file.add(
        "Time it was made, in seconds since 1970",
        Tint::Blue,
        little(Number::Signed64),
        &1_700_000_000i64.to_le_bytes(),
    );
    file.pad(32);
    file.add("A note", Tint::Green, Format::Text, POEM.as_bytes());
    file.pad(32);
    file.add("The same in Base64", Tint::Pink, Format::Text, base64(POEM.as_bytes()).as_bytes());
    file.pad(4096);
    let wave: Vec<u8> = (0..8192)
        .map(|place| {
            let (along, fade) = (place as f32 / 8192.0, 1.0 - place as f32 / 9000.0);
            ((along * along * 90.0 * TAU).sin() * fade * 12_000.0) as i16
        })
        .flat_map(i16::to_le_bytes)
        .collect();
    file.add("A sound that rises, 16 bit", Tint::Teal, little(Number::Signed16), &wave);
    file.pad(4096);
    file.bytes.resize(file.bytes.len() + 8192, 0);
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let noise: Vec<u8> = (0..16384)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as u8
        })
        .collect();
    file.add("Noise, as if packed or encrypted", Tint::Orange, Format::Hex, &noise);
    file.bytes.resize(file.bytes.len() + 4096, 0xFF);
    let table: Vec<u8> = (0..512u32).flat_map(|place| [place * place, place * 64]).flat_map(u32::to_be_bytes).collect();
    file.add("A table, big endian", Tint::Violet, Format::Number(Number::Unsigned32, Endian::Big), &table);
    file.bytes.extend(POEM.repeat(12).as_bytes());
    file.pad(16);
    file.add("End mark", Tint::Red, Format::Text, b"THE END.");
    (file.bytes, file.highlights)
}
