use std::ops::Range;

use crate::format::{Endian, Format, Number, Stretch, base64, cells, meanings};
use crate::highlight::{Highlight, Tint};

fn stretch(bytes: &[u8]) -> Stretch {
    Stretch { start: 0, bytes: bytes.to_vec(), length: bytes.len() as u64 }
}

fn words(bytes: &[u8], row: Range<u64>, format: Format, highlights: &[Highlight]) -> Vec<String> {
    cells(&stretch(bytes), row, format, highlights).into_iter().map(|cell| cell.words).collect()
}

fn highlight(range: Range<u64>, format: Format) -> Highlight {
    Highlight { id: 1, start: range.start, end: range.end, tint: Tint::Blue, format, name: String::new() }
}

#[test]
fn one_value_in_each_format() {
    assert_eq!(Format::Hex.words(&[0x0A]), "0A");
    assert_eq!(Format::Text.words(b"A"), "A");
    assert_eq!(Format::Text.words(&[0]), "·");
    assert_eq!(Format::Binary.words(&[5]), "00000101");
    assert_eq!(Format::Decimal.words(&[255]), "255");
    assert_eq!(Format::Octal.words(&[8]), "010");
    assert_eq!(Format::Base64.words(b"Man"), "TWFu");
}

#[test]
fn numbers_either_way_round() {
    let read = |number: Number, bytes: &[u8]| (number.words(bytes, Endian::Little), number.words(bytes, Endian::Big));
    let pair = |little: &str, big: &str| (little.to_owned(), big.to_owned());
    assert_eq!(read(Number::Signed8, &[0xFF]), pair("-1", "-1"));
    assert_eq!(read(Number::Unsigned16, &[1, 2]), pair("513", "258"));
    assert_eq!(read(Number::Signed16, &[0xFE, 0xFF]), pair("-2", "-257"));
    assert_eq!(read(Number::Unsigned32, &[0, 0, 0, 0x80]), pair("2147483648", "128"));
    assert_eq!(read(Number::Signed32, &[0, 0, 0, 0x80]), pair("-2147483648", "128"));
    assert_eq!(read(Number::Unsigned64, &[0xFF; 8]), pair("18446744073709551615", "18446744073709551615"));
    assert_eq!(read(Number::Signed64, &[0xFF; 8]), pair("-1", "-1"));
    assert_eq!(Number::Float32.words(&1.5f32.to_be_bytes(), Endian::Big), "1.5");
    assert_eq!(Number::Float64.words(&(-0.1f64).to_le_bytes(), Endian::Little), "-0.1");
    assert_eq!(Number::Float32.words(&f32::NAN.to_le_bytes(), Endian::Little), "NaN");
}

#[test]
fn every_value_fits_its_room() {
    let extremes = [
        [0x00; 8],
        [0xFF; 8],
        [0x7F; 8],
        [0x80; 8],
        [0, 0, 0, 0x80, 0, 0, 0, 0x80],
        f64::MIN.to_le_bytes(),
        (-f64::MIN_POSITIVE / 3.0).to_le_bytes(),
        [1, 0, 0x80, 0x80, 1, 0, 0x80, 0x80],
    ];
    for format in Format::all() {
        for bytes in &extremes {
            let words = format.words(&bytes[..format.unit()]);
            let room = format.columns() * format.unit();
            let most = if format == Format::Text { room } else { room - 1 };
            assert!(words.chars().count() <= most, "{words} in {}", format.title());
        }
    }
}

#[test]
fn formats_keep_their_codes() {
    for (place, format) in Format::all().enumerate() {
        assert_eq!(Format::coded(format.code()), Some(format));
        assert_eq!(Format::at(place), format);
        assert_eq!(format.place(), place);
    }
    assert_eq!(Format::coded("nothing"), None);
}

#[test]
fn base64_as_everyone_writes_it() {
    for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
        assert_eq!(base64(plain.as_bytes()), coded);
    }
}

#[test]
fn base64_goes_on_from_row_to_row() {
    let bytes = b"foobarfo";
    assert_eq!(words(bytes, 0..4, Format::Base64, &[]), ["Zm9v", "Ym"]);
    assert_eq!(words(bytes, 4..8, Format::Base64, &[]), ["F", "y", "Zm", "8="]);
}

#[test]
fn what_is_left_over_is_hex() {
    let format = Format::Number(Number::Unsigned32, Endian::Little);
    assert_eq!(words(&[1, 0, 0, 0, 0xAB, 0xCD], 0..8, format, &[]), ["1", "AB", "CD"]);
}

#[test]
fn a_highlight_has_a_format_of_its_own() {
    let bytes = [0x41, 1, 0, 2, 0, 0x42, 0x43, 0x44];
    let own = highlight(1..5, Format::Number(Number::Unsigned16, Endian::Little));
    assert_eq!(words(&bytes, 0..8, Format::Hex, std::slice::from_ref(&own)), ["41", "1", "2", "42", "43", "44"]);
    let over = highlight(5..7, Format::Text);
    assert_eq!(words(&bytes, 0..8, Format::Hex, &[own, over]), ["41", "1", "2", "B", "C", "44"]);
}

#[test]
fn a_value_over_two_rows_shows_once() {
    let bytes = [0, 0, 7, 0, 0, 0, 0, 0];
    let own = [highlight(2..6, Format::Number(Number::Unsigned32, Endian::Little))];
    assert_eq!(words(&bytes, 0..4, Format::Hex, &own), ["00", "00", "7"]);
    assert_eq!(words(&bytes, 4..8, Format::Hex, &own), ["…", "00", "00"]);
}

#[test]
fn meanings_of_a_few_bytes() {
    let bytes = [0x48, 0x69, 0, 0, 0, 0, 0, 0];
    let find = |chosen: &[u8], name: &str| {
        let all = meanings(chosen, &bytes, Endian::Little);
        all.into_iter().find(|meaning| meaning.name == name).unwrap().words
    };
    assert_eq!(find(&bytes[..2], "UTF-8 text").as_deref(), Some("Hi"));
    assert_eq!(find(&bytes[..2], "Unsigned 16 bit").as_deref(), Some("26952"));
    assert_eq!(find(&bytes[..2], "Hex").as_deref(), Some("48 69"));
    assert_eq!(find(&bytes[..4], "UTF-16 text").as_deref(), Some("楈·"));
    assert_eq!(find(&[0xFF], "UTF-8 text"), None);
    assert_eq!(meanings(&[1], &[1], Endian::Big)[5].words, None);
}
