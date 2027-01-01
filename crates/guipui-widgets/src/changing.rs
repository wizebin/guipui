//! One thing in place of another, with what's leaving kept until the new one has settled: for tabs, the steps of a form,
//! panels and slides. How it looks on the way is yours, as a `.motion(..)` or an `.effect_by(..)`.

use std::sync::{Arc, Mutex};

use guipui::animation::{Animated, Feel, Steps};
use guipui::component::Cx;
use guipui::element::{Element, stack};

#[derive(Clone)]
struct Page<T> {
    what: T,
    made: u64,
}

/// The turn that came to its end. Of its own type, so that it's never a state of the component's own.
#[derive(Clone, Copy, PartialEq)]
struct Rested(u64);

/// What `changing` gives.
#[derive(Clone)]
pub struct Change<T> {
    before: Option<Page<T>>,
    after: Page<T>,
    back: bool,
    /// One more each time it sets off or turns round.
    turn: u64,
    along: Animated,
}

/// Keeps what was there before `now` for as long as it takes to spring from one to the other. `key` is what has to differ
/// for that: with the same one it's the same page with something new on it. `name` is as in `cx.animated`, one
/// for each that a component has.
///
/// Going back to what's leaving turns round from where it is. Going anywhere else ends the first change at once.
pub fn changing<T, Key>(cx: &mut Cx, name: &'static str, now: T, key: impl Fn(&T) -> Key, feel: Feel) -> Change<T>
where
    T: Clone + Send + Sync + 'static,
    Key: PartialEq,
{
    let along = cx.animated(name, 1.0);
    let rested = cx.state(name, || Rested(0));
    let held = cx.memo(name, (), || {
        let after = Page { what: now.clone(), made: 0 };
        Arc::new(Mutex::new(Change { before: None, after, back: false, turn: 0, along: along.clone() }))
    });
    let mut change = held.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *rested.get() == Rested(change.turn) {
        change.settle();
    }
    change.go(now, key);
    let (turn, goal, goes) = (change.turn, if change.back { 0.0 } else { 1.0 }, change.before.is_some());
    cx.effect(name, turn, move |effects| {
        if goes {
            effects.apply(along.play(Steps::new().spring_to(goal, feel).then(rested.set(Rested(turn)))));
        }
    });
    change.clone()
}

impl<T> Change<T> {
    fn settle(&mut self) {
        if let Some(before) = self.before.take()
            && self.back
        {
            self.after = before;
            self.back = false;
            self.along.jump(1.0);
        }
    }

    fn go<Key: PartialEq>(&mut self, now: T, key: impl Fn(&T) -> Key) {
        let same = |page: &Page<T>| key(&page.what) == key(&now);
        let back = self.before.as_ref().is_some_and(same);
        if !back && !same(&self.after) {
            self.settle();
            self.turn += 1;
            self.along.jump(0.0);
            let next = Page { what: now, made: self.turn };
            self.before = Some(std::mem::replace(&mut self.after, next));
            self.back = false;
            return;
        }
        if back != self.back {
            self.turn += 1;
            self.back = back;
        }
        match &mut self.before {
            Some(before) if back => before.what = now,
            _ => self.after.what = now,
        }
    }

    /// The one that was there, while there's a change. Put it before `after` in a `stack`, which is as large as the larger of
    /// the two until the change is over.
    pub fn before<M: Clone>(&self, page: impl FnOnce(&T) -> Element<M>) -> Option<Element<M>> {
        self.before.as_ref().map(|before| shown(before, page, self.back))
    }

    /// The one that takes its place, and the only one once it has.
    pub fn after<M: Clone>(&self, page: impl FnOnce(&T) -> Element<M>) -> Element<M> {
        shown(&self.after, page, !self.back)
    }

    /// From 0, with only the one before in sight, to 1. It may go a little past either.
    pub fn along(&self) -> &Animated {
        &self.along
    }

    /// What was before and what's after, while there's a change: for which way to go, or a look for some changes only.
    pub fn both(&self) -> Option<(&T, &T)> {
        self.before.as_ref().map(|before| (&before.what, &self.after.what))
    }
}

/// The one that's leaving is kept from the pointer, the focus and screen readers.
fn shown<T, M: Clone>(page: &Page<T>, look: impl FnOnce(&T) -> Element<M>, stays: bool) -> Element<M> {
    let made = stack().key(format!("page-{}", page.made)).child(look(&page.what));
    if stays { made } else { made.disabled(true).disabled_look(|paint| paint).decorative() }
}
