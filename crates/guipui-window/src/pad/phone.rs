//! A phone tells of a controller as it's used, so it can rest meanwhile.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::Wake;
use crate::pad::told::{Followed, Post, Told};
use crate::pad::{Moved, Pad};
#[cfg(target_os = "ios")]
use crate::phone::pads;
use crate::phone::views;

static POST: Mutex<Post> = Mutex::new(Post { heard: false, waiting: VecDeque::new() });

fn post() -> MutexGuard<'static, Post> {
    POST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether anybody listens.
pub fn tell(told: Told) -> bool {
    let mut post = post();
    post.put(told);
    if post.heard {
        views::wake(Wake::Look);
    }
    post.heard
}

#[derive(Default)]
pub struct Pads(Followed);

impl Pads {
    pub fn open() -> Option<Pads> {
        post().heard = true;
        #[cfg(target_os = "ios")]
        pads::follow();
        Some(Pads::default())
    }

    pub fn moved(&mut self) -> Option<Moved> {
        self.0.waiting.append(&mut post().waiting);
        self.0.moved()
    }

    pub fn let_go(&mut self) {
        self.0.waiting.append(&mut post().waiting);
        self.0.let_go();
    }

    pub fn connected(&self) -> Vec<Pad> {
        self.0.known.clone()
    }

    pub fn any(&self) -> bool {
        !self.0.known.is_empty()
    }
}
