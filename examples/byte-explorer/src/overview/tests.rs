use std::sync::Arc;

use crate::document::Snapshot;
use crate::overview::{Kind, slice_range, slices, survey};
use crate::sample::sample;
use crate::source::Source;

fn kinds(bytes: Vec<u8>) -> Vec<Kind> {
    let snapshot = Snapshot { source: Source::held(bytes), changes: Arc::default() };
    let all = survey(&snapshot, 0..slices(snapshot.length())).unwrap();
    all.into_iter().map(|slice| slice.kind).collect()
}

#[test]
fn slices_cover_a_file_of_any_size() {
    for length in [0, 1, 31, 32, 33, 5000, 21_474_836_480, u64::MAX] {
        let mut at = 0;
        for slice in 0..slices(length) {
            let range = slice_range(slice, length);
            assert_eq!(range.start, at);
            assert!(range.end > at);
            at = range.end;
        }
        assert_eq!(at, length);
    }
}

#[test]
fn tells_what_things_are_like() {
    assert!(kinds(vec![0; 5000]).iter().all(|kind| *kind == Kind::Zeros));
    assert!(kinds(vec![0xFF; 5000]).iter().all(|kind| *kind == Kind::Repeated));
    assert!(kinds(b"Some words, and more.\n".repeat(400)).iter().all(|kind| *kind == Kind::Text));
}

#[test]
fn the_sample_has_some_of_each() {
    let found = kinds(sample().0);
    for kind in Kind::ALL {
        assert!(found.contains(&kind), "{kind:?}");
    }
}
