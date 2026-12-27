use std::sync::Arc;

use crate::document::{Changes, Snapshot};
use crate::find::{Outcome, PART, Search, Way};
use crate::source::Source;

fn snapshot(bytes: &[u8]) -> Snapshot {
    Snapshot { source: Source::held(bytes), changes: Arc::default() }
}

fn find(snapshot: &Snapshot, pattern: &[u8], way: Way, from: u64) -> Option<u64> {
    let mut search = Search::new(pattern.to_vec(), way, from, snapshot.length())?;
    loop {
        match search.step(snapshot, 1).unwrap() {
            Outcome::Found(place) => return Some(place),
            Outcome::Missing => return None,
            Outcome::More(more) => search = more,
        }
    }
}

#[test]
fn next_and_previous_go_round() {
    let snapshot = snapshot(b"abcabcab");
    assert_eq!(find(&snapshot, b"abc", Way::Next, 0), Some(0));
    assert_eq!(find(&snapshot, b"abc", Way::Next, 1), Some(3));
    assert_eq!(find(&snapshot, b"abc", Way::Next, 4), Some(0));
    assert_eq!(find(&snapshot, b"abc", Way::Next, 8), Some(0));
    assert_eq!(find(&snapshot, b"abc", Way::Previous, 3), Some(0));
    assert_eq!(find(&snapshot, b"abc", Way::Previous, 0), Some(3));
    assert_eq!(find(&snapshot, b"ab", Way::Previous, 8), Some(6));
    assert_eq!(find(&snapshot, b"ab", Way::Previous, 0), Some(6));
}

#[test]
fn what_is_not_there() {
    let snapshot = snapshot(b"abcabcab");
    for way in [Way::Next, Way::Previous] {
        assert_eq!(find(&snapshot, b"abd", way, 2), None);
        assert_eq!(find(&snapshot, b"abcabcabc", way, 0), None);
        assert_eq!(find(&snapshot, b"", way, 0), None);
    }
}

#[test]
fn across_the_parts_it_reads() {
    let mut bytes = vec![0; PART * 2 + 10];
    for place in [PART - 2, PART * 2 - 1] {
        bytes[place..place + 4].copy_from_slice(b"mark");
    }
    let snapshot = snapshot(&bytes);
    let (first, second) = (PART as u64 - 2, PART as u64 * 2 - 1);
    assert_eq!(find(&snapshot, b"mark", Way::Next, 0), Some(first));
    assert_eq!(find(&snapshot, b"mark", Way::Next, first + 1), Some(second));
    assert_eq!(find(&snapshot, b"mark", Way::Previous, second), Some(first));
    assert_eq!(find(&snapshot, b"mark", Way::Previous, first), Some(second));
}

#[test]
fn changes_not_yet_saved_are_found() {
    let changes = Changes::from([(3, b'x'), (4, b'y')]);
    let snapshot = Snapshot { source: Source::held(*b"abcdefgh"), changes: Arc::new(changes) };
    assert_eq!(find(&snapshot, b"cxyf", Way::Next, 0), Some(2));
    assert_eq!(find(&snapshot, b"cdef", Way::Next, 0), None);
}

#[test]
fn agrees_with_looking_everywhere() {
    let mut seed = 7u32;
    let bytes: Vec<u8> = (0..600)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as u8 % 3
        })
        .collect();
    let snapshot = snapshot(&bytes);
    for length in 1..6 {
        let pattern = &bytes[300..300 + length];
        let places: Vec<u64> =
            (0..=600 - length).filter(|place| bytes[*place..].starts_with(pattern)).map(|place| place as u64).collect();
        for from in 0..600 {
            let next = places.iter().find(|place| **place >= from).or(places.first()).copied();
            let previous = places.iter().rev().find(|place| **place < from).or(places.last()).copied();
            assert_eq!(find(&snapshot, pattern, Way::Next, from), next);
            assert_eq!(find(&snapshot, pattern, Way::Previous, from), previous);
        }
    }
}
