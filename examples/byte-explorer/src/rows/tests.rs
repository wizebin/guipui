use guipui::geometry::{Point, Size};

use crate::rows::{EDGE, LETTER, ROW, Rows, letters_to, offset_digits};

fn rows(length: u64) -> Rows {
    let mut rows = Rows::default();
    rows.fit(Size::new(1000.0, ROW * 10.0 + 5.0), length, Some(16), [3, 1]);
    rows
}

#[test]
fn scrolling_is_exact_in_a_huge_file() {
    let length = 1 << 62;
    let mut rows = rows(length);
    rows.reveal(length / 2);
    let start = rows.top;
    for _ in 0..1000 {
        rows.scroll(5.5);
    }
    assert_eq!(rows.top, start + 250);
    for _ in 0..1000 {
        rows.scroll(-5.5);
    }
    assert_eq!(rows.top, start);
    rows.scroll(f32::MAX);
    assert_eq!(rows.in_view().end, length);
}

#[test]
fn stops_at_both_ends() {
    let mut rows = rows(16 * 100);
    rows.scroll(-50.0);
    assert_eq!((rows.top, rows.into), (0, 0.0));
    rows.scroll(1e9);
    assert_eq!((rows.top, rows.into), (89, 17.0));
    assert_eq!(rows.in_view(), 89 * 16..1600);
}

#[test]
fn a_short_file_does_not_scroll() {
    let mut rows = rows(40);
    rows.scroll(100.0);
    assert_eq!((rows.top, rows.into), (0, 0.0));
    assert_eq!(rows.in_view(), 0..40);
}

#[test]
fn revealing_moves_no_further_than_needed() {
    let mut rows = rows(16 * 100);
    rows.reveal(16 * 5);
    assert_eq!(rows.top, 0);
    rows.reveal(16 * 10);
    assert_eq!((rows.top, rows.into), (0, 17.0));
    rows.reveal(16 * 3);
    assert_eq!((rows.top, rows.into), (0, 17.0));
    rows.reveal(0);
    assert_eq!((rows.top, rows.into), (0, 0.0));
}

#[test]
fn finds_the_byte_under_a_point() {
    let rows = rows(16 * 100 - 3);
    let at = |place: u64, row: f32| Point::new(EDGE + letters_to(place, 3) as f32 * LETTER + 2.0, row * ROW + 2.0);
    assert_eq!(rows.under(at(0, 0.0), 3), 0);
    assert_eq!(rows.under(at(9, 2.0), 3), 41);
    assert_eq!(rows.under(Point::new(-50.0, -50.0), 3), 0);
    assert_eq!(rows.under(Point::new(9999.0, 0.0), 3), 15);
}

#[test]
fn changing_the_width_keeps_the_place() {
    let mut rows = rows(1 << 40);
    rows.reveal(1 << 30);
    let first = rows.in_view().start;
    rows.fit(Size::new(1000.0, 225.0), 1 << 40, Some(8), [3, 1]);
    assert_eq!(rows.in_view().start, first);
}

#[test]
fn offsets_have_room() {
    assert_eq!(offset_digits(5), 8);
    assert_eq!(offset_digits(21_474_836_480), 10);
    assert_eq!(offset_digits(u64::MAX), 16);
}
