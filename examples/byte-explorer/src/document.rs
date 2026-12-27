use std::collections::BTreeMap;
use std::io;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use crate::source::Source;

pub type Changes = BTreeMap<u64, u8>;

/// What a file holds with the changes made to it so far. Cheap to copy, for work done elsewhere.
#[derive(Clone)]
pub struct Snapshot {
    pub source: Source,
    pub changes: Arc<Changes>,
}

impl Snapshot {
    pub fn length(&self) -> u64 {
        self.source.length()
    }

    pub fn read(&self, start: u64, into: &mut [u8]) -> io::Result<usize> {
        let count = self.source.read(start, into)?;
        if count > 0 && !self.changes.is_empty() {
            for (at, byte) in self.changes.range(start..start + count as u64) {
                into[(at - start) as usize] = *byte;
            }
        }
        Ok(count)
    }

    pub fn bytes(&self, range: Range<u64>) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; range.end.min(self.length()).saturating_sub(range.start) as usize];
        let count = self.read(range.start, &mut bytes)?;
        bytes.truncate(count);
        Ok(bytes)
    }

    pub fn is_changed(&self, range: Range<u64>) -> bool {
        self.changes.range(range).next().is_some()
    }
}

struct Step {
    start: u64,
    before: Vec<u8>,
    after: Vec<u8>,
}

pub struct Document {
    pub name: String,
    pub path: Option<PathBuf>,
    now: Snapshot,
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl Document {
    pub fn new(name: impl Into<String>, path: Option<PathBuf>, source: Source) -> Document {
        let now = Snapshot { source, changes: Arc::default() };
        Document { name: name.into(), path, now, done: Vec::new(), undone: Vec::new() }
    }

    pub fn now(&self) -> &Snapshot {
        &self.now
    }

    pub fn length(&self) -> u64 {
        self.now.length()
    }

    pub fn changed(&self) -> usize {
        self.now.changes.len()
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Puts bytes over those at `start`. One that `joins` is undone together with the step just before it, if that was
    /// at the same place.
    pub fn overwrite(&mut self, start: u64, bytes: &[u8], joins: bool) -> io::Result<()> {
        let before = self.now.bytes(start..start.saturating_add(bytes.len() as u64))?;
        let after = bytes[..before.len()].to_vec();
        if after.is_empty() || (before == after && !joins) {
            return Ok(());
        }
        self.put(start, &after)?;
        self.undone.clear();
        match self.done.last_mut() {
            Some(last) if joins && last.start == start && last.after.len() == after.len() => last.after = after,
            _ => self.done.push(Step { start, before, after }),
        }
        Ok(())
    }

    /// Gives where the change was.
    pub fn undo(&mut self) -> io::Result<Option<Range<u64>>> {
        let Some(step) = self.done.pop() else {
            return Ok(None);
        };
        self.put(step.start, &step.before)?;
        let range = step.start..step.start + step.before.len() as u64;
        self.undone.push(step);
        Ok(Some(range))
    }

    pub fn redo(&mut self) -> io::Result<Option<Range<u64>>> {
        let Some(step) = self.undone.pop() else {
            return Ok(None);
        };
        self.put(step.start, &step.after)?;
        let range = step.start..step.start + step.after.len() as u64;
        self.done.push(step);
        Ok(Some(range))
    }

    /// Everything here is now in `source`, so nothing is changed any more. Undoing still works from there.
    pub fn saved(&mut self, source: Source) {
        self.now = Snapshot { source, changes: Arc::default() };
    }

    fn put(&mut self, start: u64, bytes: &[u8]) -> io::Result<()> {
        let mut original = vec![0; bytes.len()];
        self.now.source.read(start, &mut original)?;
        let changes = Arc::make_mut(&mut self.now.changes);
        for (at, (byte, was)) in (start..).zip(bytes.iter().zip(original)) {
            if *byte == was {
                changes.remove(&at);
            } else {
                changes.insert(at, *byte);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
