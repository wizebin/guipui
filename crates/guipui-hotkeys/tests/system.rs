//! With the system itself. These take unlikely shortcuts for a moment.
#![cfg(any(target_os = "macos", windows))]

use guipui::event::{Key, Shortcut};
use guipui_hotkeys::{Hotkeys, Refused};

#[test]
#[ignore = "takes shortcuts from the whole system for a moment"]
fn shortcuts_are_held_refused_when_taken_and_let_go_of() {
    let unlikely = |number| Shortcut::new(Key::Function(number)).control().alt().shift();
    let mut first = Hotkeys::new(|_| {}).expect("the system allows it");
    let mut second = Hotkeys::new(|_| {}).expect("the system allows two");
    assert_eq!(first.set([("one", unlikely(13)), ("two", unlikely(14)), ("two again", unlikely(14))]).len(), 1);
    let taken = [("mine".to_owned(), Refused::Taken)];
    assert_eq!(second.set([("mine", unlikely(13))]), taken);
    assert_eq!(first.set([("one", unlikely(15))]), []);
    assert_eq!(second.set([("mine", unlikely(13))]), [], "it was let go of");
    first.pause(true);
    assert_eq!(second.set([("mine", unlikely(15))]), [], "nothing is held while paused");
    assert_eq!(first.pause(false), [("one".to_owned(), Refused::Taken)]);
    drop(second);
    assert_eq!(first.set([("one", unlikely(15))]), []);
}
