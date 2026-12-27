use crate::pad::{Moved, Pad};

/// Never made.
pub enum Pads {}

impl Pads {
    pub fn open() -> Option<Pads> {
        None
    }

    pub fn moved(&mut self) -> Option<Moved> {
        match *self {}
    }

    pub fn connected(&self) -> Vec<Pad> {
        match *self {}
    }

    pub fn any(&self) -> bool {
        match *self {}
    }
}
