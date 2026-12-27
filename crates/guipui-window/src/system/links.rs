use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager};
use winit::event_loop::EventLoopProxy;

use crate::Wake;
use crate::link::Link;

const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
const DIRECT: u32 = u32::from_be_bytes(*b"----");

pub struct Kept {
    proxy: EventLoopProxy<Wake>,
}

define_class!(
    // SAFETY: NSObject asks nothing of what's made from it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuipuiLinks"]
    #[ivars = Kept]
    pub struct Links;

    unsafe impl NSObjectProtocol for Links {}

    impl Links {
        #[unsafe(method(followed:reply:))]
        fn followed(&self, event: &NSAppleEventDescriptor, _reply: Option<&AnyObject>) {
            // SAFETY: it takes a four letter code, and gives back a descriptor or nothing.
            let address: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT] };
            if let Some(address) = address.and_then(|address| address.stringValue()) {
                let _ = self.ivars().proxy.send_event(Wake::Link(Link::parse(&address.to_string())));
            }
        }
    }
);

impl Links {
    /// Hears of links for as long as it's kept.
    pub fn hear(proxy: EventLoopProxy<Wake>) -> Option<Retained<Links>> {
        let made = Links::alloc(MainThreadMarker::new()?).set_ivars(Kept { proxy });
        // SAFETY: NSObject's own `init`.
        let links: Retained<Links> = unsafe { msg_send![super(made), init] };
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: `followed` takes the two descriptors such a handler is given.
        let _: () = unsafe {
            msg_send![&manager, setEventHandler: &*links, andSelector: sel!(followed:reply:), forEventClass: GET_URL, andEventID: GET_URL]
        };
        Some(links)
    }

    pub fn stop() {
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: it takes two four letter codes.
        let _: () = unsafe { msg_send![&manager, removeEventHandlerForEventClass: GET_URL, andEventID: GET_URL] };
    }
}
