use crate::place::{grouped, read_hex, read_place, size};

#[test]
fn offsets_in_hex_and_decimal() {
    assert_eq!(read_place("496", 0), Some(496));
    assert_eq!(read_place(" 0x1f0 ", 0), Some(496));
    assert_eq!(read_place("1F0h", 0), Some(496));
    assert_eq!(read_place("$1f0", 0), Some(496));
    assert_eq!(read_place("ff", 0), Some(255));
    assert_eq!(read_place("1,000_000", 0), Some(1_000_000));
    assert_eq!(read_place("0xFFFFFFFFFFFFFFFF", 0), Some(u64::MAX));
    for wrong in ["", "0x", "12z", "0x1FFFFFFFFFFFFFFFF", "+-1", "é"] {
        assert_eq!(read_place(wrong, 0), None, "{wrong}");
    }
}

#[test]
fn offsets_from_here() {
    assert_eq!(read_place("+16", 100), Some(116));
    assert_eq!(read_place("-0x10", 100), Some(84));
    assert_eq!(read_place("-101", 100), None);
    assert_eq!(read_place("+1", u64::MAX), None);
}

#[test]
fn bytes_in_hex() {
    assert_eq!(read_hex("89 50 4e47"), Some(vec![0x89, 0x50, 0x4E, 0x47]));
    assert_eq!(read_hex("0x0D, 0x0A"), Some(vec![13, 10]));
    for wrong in ["", " ", "123", "zz"] {
        assert_eq!(read_hex(wrong), None, "{wrong}");
    }
}

#[test]
fn numbers_for_people() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(21_474_836_480), "21,474,836,480");
    assert_eq!(size(1), "1 byte");
    assert_eq!(size(999_950), "1.0 MB");
    assert_eq!(size(21_474_836_480), "21.5 GB");
}
