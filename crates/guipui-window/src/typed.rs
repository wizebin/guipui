//! What was typed in a field of the system's that stands in for one of ours.

#[derive(Debug, PartialEq, Eq)]
pub struct Typed {
    pub start: usize,
    pub end: usize,
    pub with: String,
    pub anchor: usize,
    pub caret: usize,
}

/// A page and a phone count in UTF-16.
pub fn units(text: &str, bytes: usize) -> u32 {
    text.get(..bytes).unwrap_or(text).encode_utf16().count() as u32
}

pub fn bytes(text: &str, units: u32) -> usize {
    let mut left = units as usize;
    for (at, letter) in text.char_indices() {
        if left == 0 {
            return at;
        }
        left = left.saturating_sub(letter.len_utf16());
    }
    text.len()
}

/// The one change that makes `after` of `before`, with what's selected in `after`.
pub fn between(before: &str, after: &str, [start, end]: [u32; 2]) -> Typed {
    let same = |pair: &((usize, char), (usize, char))| pair.0.1 == pair.1.1;
    let head = before.char_indices().zip(after.char_indices()).take_while(same).last();
    let head = head.map_or(0, |((at, letter), _)| at + letter.len_utf8());
    let ends = before[head..].chars().rev().zip(after[head..].chars().rev());
    let tail: usize = ends.take_while(|(one, other)| one == other).map(|(letter, _)| letter.len_utf8()).sum();
    Typed {
        start: head,
        end: before.len() - tail,
        with: after[head..after.len() - tail].to_owned(),
        anchor: bytes(after, start),
        caret: bytes(after, end),
    }
}

#[cfg(test)]
mod tests {
    use super::{Typed, between, bytes, units};

    fn typed(start: usize, end: usize, with: &str, caret: usize) -> Typed {
        Typed { start, end, with: with.to_owned(), anchor: caret, caret }
    }

    #[test]
    fn a_correction_is_one_change() {
        assert_eq!(between("teh cat", "the cat", [3, 3]), typed(1, 3, "he", 3));
        assert_eq!(between("the ca", "the cat", [7, 7]), typed(6, 6, "t", 7));
        assert_eq!(between("aaa", "aa", [1, 1]), typed(2, 3, "", 1));
        assert_eq!(between("one", "one", [0, 0]), typed(3, 3, "", 0));
    }

    #[test]
    fn letters_of_two_units_are_kept_whole() {
        assert_eq!(between("a😀b", "a😀cb", [4, 4]), typed(5, 5, "c", 6));
        assert_eq!((units("a😀b", 5), bytes("a😀b", 3)), (3, 5));
    }
}
