//! VoiceOver asks what something is called once, as it comes to it, and goes on saying that. It only asks again about what
//! has the trait for changing often, which AccessKit gives to nothing that a press works on.

use std::cell::RefCell;
use std::collections::HashSet;
use std::mem::transmute;
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{msg_send, sel};
use objc2_foundation::NSString;
use objc2_ui_kit::{UIAccessibilityTraitUpdatesFrequently, UIAccessibilityTraits};

type Traits = unsafe extern "C-unwind" fn(&AnyObject, Sel) -> UIAccessibilityTraits;

static OWN: OnceLock<Traits> = OnceLock::new();

thread_local! {
    static RENAMED: RefCell<HashSet<String>> = RefCell::default();
}

unsafe extern "C-unwind" fn traits(element: &AnyObject, asked: Sel) -> UIAccessibilityTraits {
    // SAFETY: only ever put in place of the one that's called here, on an element that has a label to ask for.
    let (own, name) = unsafe {
        let name: Option<Retained<NSString>> = msg_send![element, accessibilityLabel];
        (OWN.get().map_or(0, |own| own(element, asked)), name)
    };
    let changes = name.is_some_and(|name| RENAMED.with_borrow(|renamed| renamed.contains(&name.to_string())));
    // SAFETY: a number that's the system's own.
    if changes { own | unsafe { UIAccessibilityTraitUpdatesFrequently } } else { own }
}

pub fn ask_again_about<'a>(renamed: impl Iterator<Item = &'a str>) {
    RENAMED.set(renamed.map(str::to_owned).collect());
    if OWN.get().is_some() {
        return;
    }
    // It isn't there until AccessKit has made an element.
    let Some(method) =
        AnyClass::get(c"AccessKitNode").and_then(|class| class.instance_method(sel!(accessibilityTraits)))
    else {
        return;
    };
    // SAFETY: both take nothing and give the traits. `OWN` is set first, and it's all on the main thread.
    unsafe {
        let _ = OWN.set(transmute::<Imp, Traits>(method.implementation()));
        method.set_implementation(transmute::<Traits, Imp>(traits));
    }
}
