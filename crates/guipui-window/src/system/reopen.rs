use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager};
use winit::event_loop::EventLoopProxy;

use crate::Wake;

const CORE: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN: u32 = u32::from_be_bytes(*b"rapp");

pub struct Kept {
    proxy: EventLoopProxy<Wake>,
}

define_class!(
    // SAFETY: NSObject asks nothing of what's made from it, and only what it keeps has a `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuipuiReopened"]
    #[ivars = Kept]
    pub struct Reopened;

    unsafe impl NSObjectProtocol for Reopened {}

    impl Reopened {
        #[unsafe(method(reopened:reply:))]
        fn reopened(&self, _event: &NSAppleEventDescriptor, _reply: Option<&AnyObject>) {
            let _ = self.ivars().proxy.send_event(Wake::Reopened);
        }
    }
);

impl Reopened {
    /// Hears of presses on the icon in the Dock for as long as it's kept. AppKit's own handler, which this takes the place
    /// of, is only there once the application has launched.
    pub fn hear(proxy: EventLoopProxy<Wake>) -> Option<Retained<Reopened>> {
        let made = Reopened::alloc(MainThreadMarker::new()?).set_ivars(Kept { proxy });
        // SAFETY: NSObject's own `init`.
        let reopened: Retained<Reopened> = unsafe { msg_send![super(made), init] };
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: `reopened` takes the two descriptors such a handler is given.
        let _: () = unsafe {
            msg_send![&manager, setEventHandler: &*reopened, andSelector: sel!(reopened:reply:), forEventClass: CORE, andEventID: REOPEN]
        };
        Some(reopened)
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: it takes two four letter codes.
        let _: () = unsafe { msg_send![&manager, removeEventHandlerForEventClass: CORE, andEventID: REOPEN] };
    }
}
