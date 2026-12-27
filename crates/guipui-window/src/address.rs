use crate::link::Link;

/// What a browser has for the address of its page, and a window hasn't.
#[derive(Default)]
pub struct Address {}

impl Address {
    pub fn first(&self) -> Option<Link> {
        None
    }

    pub fn show(&mut self, _now: Link) {}
}
