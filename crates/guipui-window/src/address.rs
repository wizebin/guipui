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
        let is_at = |place: Option<&Link>| place.is_some_and(|place| place.same_page(&now));
        if is_at(self.0.last()) {
            self.0.pop();
        } else if self.0.len() > 1 && is_at(self.0.get(self.0.len() - 2)) {
            // The way back that's on the page was taken.
            self.0.truncate(self.0.len() - 2);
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

    #[test]
    fn going_to_the_page_before_is_going_back() {
        let mut steps = Steps::default();
        for place in ["", "people", "people/3", "people", ""] {
            steps.show(Link::new(place));
        }
        assert_eq!(steps.back(), None, "so it leaves from the first page");
        for place in ["people", "", "places"] {
            steps.show(Link::new(place));
        }
        assert_eq!(steps.back(), Some(Link::new("")));
        assert_eq!(steps.back(), None);
    }
}
