//! What each element of a tree is known by from one frame to the next.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u64);

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

impl NodeId {
    pub const ROOT: NodeId = NodeId(FNV_OFFSET);

    pub fn keyed(self, key: &str) -> NodeId {
        // The 0xff marker keeps a key from colliding with an index that hashes to the same bytes.
        self.mix(&[0xff]).mix(key.as_bytes())
    }

    pub fn indexed(self, index: usize) -> NodeId {
        self.mix(&[0xfe]).mix(&(index as u64).to_le_bytes())
    }

    fn mix(self, bytes: &[u8]) -> NodeId {
        let mut hash = self.0;
        for byte in bytes {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        NodeId(hash)
    }
}

thread_local! {
    static MAKER: Cell<NodeId> = const { Cell::new(NodeId::ROOT) };
}

/// The component that's rendering, or `ROOT` outside of any.
pub(crate) fn maker() -> NodeId {
    MAKER.get()
}

struct Restored(NodeId);

impl Drop for Restored {
    fn drop(&mut self) {
        MAKER.set(self.0);
    }
}

pub(crate) fn made_by<Made>(component: NodeId, make: impl FnOnce() -> Made) -> Made {
    let _restored = Restored(MAKER.replace(component));
    make()
}

#[derive(Default)]
pub struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 << 8) | *byte as u64;
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

pub type IdMap<Value> = std::collections::HashMap<NodeId, Value, std::hash::BuildHasherDefault<IdHasher>>;
pub type IdSet = std::collections::HashSet<NodeId, std::hash::BuildHasherDefault<IdHasher>>;
