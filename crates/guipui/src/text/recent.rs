//! What was worked out for texts lately. Long ones are kept only up to a size, as each edit of one makes another.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

pub const LONG: usize = 8_192;
const LONG_KEPT: usize = 512 * 1024;
const ALWAYS_KEPT: usize = 2;

pub struct Recent<K, V> {
    short: HashMap<K, V>,
    long: VecDeque<(K, usize, V)>,
    most: usize,
}

impl<K: Hash + Eq, V> Recent<K, V> {
    pub fn new(most: usize) -> Recent<K, V> {
        Recent { short: HashMap::new(), long: VecDeque::new(), most }
    }

    pub fn get(&mut self, key: &K, length: usize) -> Option<&V> {
        if length < LONG {
            return self.short.get(key);
        }
        let place = self.long.iter().position(|(known, ..)| known == key)?;
        let found = self.long.remove(place)?;
        self.long.push_back(found);
        self.long.back().map(|(.., value)| value)
    }

    pub fn insert(&mut self, key: K, length: usize, value: V) {
        if length < LONG {
            if self.short.len() >= self.most {
                self.short.clear();
            }
            self.short.insert(key, value);
            return;
        }
        self.long.push_back((key, length, value));
        let mut whole: usize = self.long.iter().map(|(_, length, _)| length).sum();
        while whole > LONG_KEPT && self.long.len() > ALWAYS_KEPT {
            whole -= self.long.pop_front().map_or(0, |(_, length, _)| length);
        }
    }

    pub fn clear_short(&mut self) {
        self.short.clear();
    }

    pub fn clear(&mut self) {
        self.short.clear();
        self.long.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{LONG, LONG_KEPT, Recent};

    #[test]
    fn long_texts_are_kept_only_up_to_a_size() {
        let mut recent = Recent::new(100);
        let most = LONG_KEPT / LONG;
        for number in 0..most * 2 {
            recent.insert(number, LONG, number);
            assert_eq!(recent.get(&0, LONG), Some(&0), "one that's used stays");
        }
        assert_eq!(recent.long.len(), most);
        assert_eq!(recent.get(&(most * 2 - 1), LONG), Some(&(most * 2 - 1)));
        assert_eq!(recent.get(&1, LONG), None);
        recent.insert(1, LONG_KEPT * 2, 1);
        assert_eq!(recent.get(&1, LONG_KEPT * 2), Some(&1), "however long the one in use is");
    }
}
