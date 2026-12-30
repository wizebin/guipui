//! A phone tells of a controller as it's used, so it can rest meanwhile.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use crate::Wake;
use crate::pad::{Moved, Pad, moves};
#[cfg(target_os = "ios")]
use crate::phone::pads;
use crate::phone::views;

pub enum Told {
    Here(Pad),
    Gone(usize),
}

/// None until somebody listens.
static TOLD: Mutex<Option<VecDeque<Told>>> = Mutex::new(None);

/// Whether anybody listens.
pub fn tell(told: Told) -> bool {
    let mut waiting = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(waiting) = &mut *waiting else { return false };
    waiting.push_back(told);
    views::wake(Wake::Look);
    true
}

#[derive(Default)]
pub struct Pads {
    known: Vec<Pad>,
    done: VecDeque<Moved>,
}

impl Pads {
    pub fn open() -> Option<Pads> {
        TOLD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default();
        #[cfg(target_os = "ios")]
        pads::follow();
        Some(Pads::default())
    }

    fn take_in(&mut self, told: Told) {
        match told {
            Told::Here(pad) => match self.known.iter_mut().find(|known| known.id == pad.id) {
                Some(known) => {
                    self.done.extend(moves(known, &pad));
                    *known = pad;
                }
                None => {
                    self.done.extend(moves(&Pad::default(), &pad));
                    self.known.push(pad);
                }
            },
            Told::Gone(id) => {
                self.known.retain(|known| known.id != id);
                self.done.push_back(Moved::Gone);
            }
        }
    }

    pub fn moved(&mut self) -> Option<Moved> {
        let told = TOLD.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(std::mem::take);
        told.into_iter().flatten().for_each(|told| self.take_in(told));
        self.done.pop_front()
    }

    pub fn connected(&self) -> Vec<Pad> {
        self.known.clone()
    }

    pub fn any(&self) -> bool {
        !self.known.is_empty()
    }
}
