//! Follows controllers that tell of themselves, each time with all of how they are.

use std::collections::VecDeque;

use crate::pad::{Moved, Pad, moves};

pub enum Told {
    Here(Pad),
    Gone(usize),
}

pub struct Post {
    pub heard: bool,
    pub waiting: VecDeque<Told>,
}

impl Post {
    /// Until somebody listens, only how each one is now is kept.
    pub fn put(&mut self, told: Told) {
        if !self.heard {
            let (Told::Here(Pad { id, .. }) | Told::Gone(id)) = &told;
            self.waiting.retain(|waiting| !matches!(waiting, Told::Here(pad) if pad.id == *id));
            if matches!(told, Told::Gone(_)) {
                return;
            }
        }
        self.waiting.push_back(told);
    }
}

#[derive(Default)]
pub struct Followed {
    pub known: Vec<Pad>,
    pub waiting: VecDeque<Told>,
    done: VecDeque<Moved>,
}

impl Followed {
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

    /// One thing after another, with `known` as it was at that moment.
    pub fn moved(&mut self) -> Option<Moved> {
        while self.done.is_empty() {
            let told = self.waiting.pop_front()?;
            self.take_in(told);
        }
        self.done.pop_front()
    }

    /// Takes everything as let go of, as when the application is left with something held.
    pub fn let_go(&mut self) {
        while let Some(told) = self.waiting.pop_front() {
            self.take_in(told);
        }
        for pad in self.known.clone() {
            self.take_in(Told::Here(Pad { id: pad.id, name: pad.name, ..Pad::default() }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Followed, Post, Told};
    use crate::pad::{Moved, Pad, PadButton};

    fn holding(id: usize, buttons: &[PadButton]) -> Told {
        Told::Here(Pad { id, buttons: buttons.to_vec(), ..Pad::default() })
    }

    #[test]
    fn only_how_each_is_now_waits_for_somebody_to_listen() {
        let mut post = Post { heard: false, waiting: Default::default() };
        for told in [holding(1, &[]), holding(2, &[]), holding(1, &[PadButton::East]), Told::Gone(2)] {
            post.put(told);
        }
        assert!(matches!(&post.waiting.make_contiguous()[..], [Told::Here(pad)] if pad.is_down(PadButton::East)));
    }

    #[test]
    fn a_quick_press_is_seen_and_leaving_lets_go() {
        let mut pads = Followed::default();
        pads.waiting.extend([holding(1, &[PadButton::South]), holding(1, &[])]);
        assert_eq!(pads.moved(), Some(Moved::Down(PadButton::South)));
        assert!(pads.known[0].is_down(PadButton::South), "it's down until its release is heard");
        assert_eq!(pads.moved(), Some(Moved::Up(PadButton::South)));
        assert_eq!((pads.moved(), pads.known[0].buttons.len()), (None, 0));

        pads.waiting.push_back(holding(1, &[PadButton::Down]));
        pads.let_go();
        assert_eq!(pads.moved(), Some(Moved::Down(PadButton::Down)));
        assert_eq!(pads.moved(), Some(Moved::Up(PadButton::Down)));
        assert_eq!(pads.moved(), None);
        pads.waiting.push_back(Told::Gone(1));
        assert_eq!(pads.moved(), Some(Moved::Gone));
        assert!(pads.known.is_empty());
    }
}
