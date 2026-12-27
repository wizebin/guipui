use std::io;

use crate::document::Snapshot;

const PART: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Next,
    Previous,
}

/// A search that's done a stretch at a time, so that it can be stopped and say how far it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    pub pattern: Vec<u8>,
    pub way: Way,
    /// The next place to look at. Going back, the first of those already looked at.
    at: u64,
    left: u64,
    starts: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Found(u64),
    Missing,
    More(Search),
}

impl Search {
    /// From `from`, and round again from the other end of the file.
    pub fn new(pattern: Vec<u8>, way: Way, from: u64, length: u64) -> Option<Search> {
        let starts = (length + 1).checked_sub(pattern.len() as u64).filter(|starts| *starts > 0)?;
        let at = if from > starts || (way == Way::Next && from == starts) { 0 } else { from };
        let at = if way == Way::Previous && from > starts { starts } else { at };
        (!pattern.is_empty()).then_some(Search { pattern, way, at, left: starts, starts })
    }

    pub fn done(&self) -> f32 {
        1.0 - (self.left as f64 / self.starts as f64) as f32
    }

    pub fn step(mut self, snapshot: &Snapshot, most: u64) -> io::Result<Outcome> {
        let mut looked = 0;
        let mut room = vec![0; PART + self.pattern.len() - 1];
        while self.left > 0 && looked < most {
            let count = match self.way {
                Way::Next => (self.starts - self.at).min(PART as u64),
                Way::Previous => {
                    if self.at == 0 {
                        self.at = self.starts;
                    }
                    self.at.min(PART as u64)
                }
            }
            .min(self.left);
            let start = if self.way == Way::Next { self.at } else { self.at - count };
            let wanted = count as usize + self.pattern.len() - 1;
            let read = snapshot.read(start, &mut room[..wanted])?;
            let found = match self.way {
                Way::Next => first_in(&room[..read], &self.pattern),
                Way::Previous => last_in(&room[..read], &self.pattern),
            };
            if let Some(place) = found {
                return Ok(Outcome::Found(start + place as u64));
            }
            self.at = match self.way {
                Way::Next if self.at + count == self.starts => 0,
                Way::Next => self.at + count,
                Way::Previous => start,
            };
            self.left -= count;
            looked += count;
        }
        Ok(if self.left == 0 { Outcome::Missing } else { Outcome::More(self) })
    }
}

fn first_in(bytes: &[u8], pattern: &[u8]) -> Option<usize> {
    let last = pattern.len() - 1;
    let mut skip = [pattern.len(); 256];
    for (place, byte) in pattern[..last].iter().enumerate() {
        skip[*byte as usize] = last - place;
    }
    let mut end = last;
    while end < bytes.len() {
        let byte = bytes[end];
        if byte == pattern[last] && bytes[end - last..end] == pattern[..last] {
            return Some(end - last);
        }
        end += skip[byte as usize];
    }
    None
}

fn last_in(bytes: &[u8], pattern: &[u8]) -> Option<usize> {
    let mut skip = [pattern.len(); 256];
    for (place, byte) in pattern.iter().enumerate().skip(1).rev() {
        skip[*byte as usize] = place;
    }
    let mut start = bytes.len().checked_sub(pattern.len())?;
    loop {
        let byte = bytes[start];
        if byte == pattern[0] && bytes[start..start + pattern.len()] == *pattern {
            return Some(start);
        }
        start = start.checked_sub(skip[byte as usize])?;
    }
}

#[cfg(test)]
mod tests;
