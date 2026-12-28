#[cfg(target_os = "android")]
use std::cell::RefCell;

use crate::link::Link;

/// The places an application has been, for a phone's Back.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Default)]
struct Steps(Vec<Link>);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
impl Steps {
    fn show(&mut self, now: Link) {
        if self.0.last().is_some_and(|last| last.same_page(&now)) {
            self.0.pop();
        }
        self.0.push(now);
    }

    fn back(&mut self) -> Option<Link> {
        if self.0.len() > 1 {
            self.0.pop();
            return self.0.last().cloned();
        }
        None
    }
}

#[cfg(target_os = "android")]
thread_local! {
    static STEPS: RefCell<Steps> = const { RefCell::new(Steps(Vec::new())) };
}

#[cfg(target_os = "android")]
pub fn back() -> Option<Link> {
    STEPS.with_borrow_mut(Steps::back)
}

/// What a browser has for the address of its page. A window has none to show.
#[derive(Default)]
pub struct Address {}

impl Address {
    pub fn first(&self) -> Option<Link> {
        None
    }

    #[cfg(target_os = "android")]
    pub fn show(&mut self, now: Link) {
        STEPS.with_borrow_mut(|steps| steps.show(now));
    }

    #[cfg(not(target_os = "android"))]
    pub fn show(&mut self, _now: Link) {}
}

#[cfg(test)]
mod tests {
    use super::Steps;
    use crate::link::Link;

    #[test]
    fn back_goes_over_pages_and_not_what_changes_in_them() {
        let mut steps = Steps::default();
        assert_eq!(steps.back(), None);
        for place in [Link::new(""), Link::new("people"), Link::new("people").with("find", "a"), Link::new("people/3")]
        {
            steps.show(place);
        }
        assert_eq!(steps.back(), Some(Link::new("people").with("find", "a")));
        assert_eq!(steps.back(), Some(Link::new("")));
        assert_eq!(steps.back(), None);
    }
}
