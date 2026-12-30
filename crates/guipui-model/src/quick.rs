//! Finding things by numbers of our own giving, which nobody can choose badly on purpose.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub type ByNumber<Value> = HashMap<u64, Value, BuildHasherDefault<Quick>>;

#[derive(Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }

    fn write_u64(&mut self, number: u64) {
        self.0 = (self.0 ^ number).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(26);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
