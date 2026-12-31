//! Hears the system quit the application, as when logging out. AppKit then ends the process while the event loop is still
//! running, so nothing that waits for that to stop would be done.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSApplicationTerminateReply};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSNotification};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

use crate::Closing;
use crate::host::Host;

/// What an Apple event to quit has when it's for logging out, restarting or shutting down.
const REASON: u32 = u32::from_be_bytes(*b"why?");

/// The host, where the system can reach it as well as winit. Either can come while the other is at work, as when an
/// application shows a dialog of the system's and waits.
pub struct Shared<M: Clone + 'static>(Rc<RefCell<Host<M>>>);

trait Quits {
    fn may_quit(&self, why: Closing) -> bool;
    fn finish(&self);
}

pub struct Asked {
    host: Box<dyn Quits>,
}

define_class!(
    // SAFETY: NSObject asks nothing of what's made from it, and it has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuipuiQuitting"]
    #[ivars = Asked]
    pub struct Quitting;

    unsafe impl NSObjectProtocol for Quitting {}

    unsafe impl NSApplicationDelegate for Quitting {
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _application: &NSApplication) -> NSApplicationTerminateReply {
            if self.ivars().host.may_quit(why()) {
                NSApplicationTerminateReply::TerminateNow
            } else {
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _told: &NSNotification) {
            self.ivars().host.finish();
        }
    }
);

fn why() -> Closing {
    let event = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent();
    let reason: Option<Retained<NSAppleEventDescriptor>> =
        // SAFETY: it takes a four letter code, and gives a descriptor or nothing.
        event.and_then(|event| unsafe { msg_send![&event, attributeDescriptorForKeyword: REASON] });
    if reason.is_some() { Closing::System } else { Closing::Quit }
}

impl Quitting {
    /// For as long as it's kept, as AppKit doesn't keep it.
    pub fn hear<M: Clone + 'static>(host: Host<M>) -> (Shared<M>, Option<Retained<Quitting>>) {
        let shared = Rc::new(RefCell::new(host));
        let heard = MainThreadMarker::new().map(|main| {
            let made = Quitting::alloc(main).set_ivars(Asked { host: Box::new(Rc::downgrade(&shared)) });
            // SAFETY: NSObject's own `init`.
            let quitting: Retained<Quitting> = unsafe { msg_send![super(made), init] };
            NSApplication::sharedApplication(main).setDelegate(Some(ProtocolObject::from_ref(&*quitting)));
            quitting
        });
        (Shared(shared), heard)
    }
}

impl<M: Clone + 'static> Quits for Weak<RefCell<Host<M>>> {
    fn may_quit(&self, why: Closing) -> bool {
        self.upgrade().is_none_or(|host| host.try_borrow_mut().is_ok_and(|mut host| host.may_close(why)))
    }

    fn finish(&self) {
        if let Some(host) = self.upgrade()
            && let Ok(mut host) = host.try_borrow_mut()
        {
            host.finish();
        }
    }
}

impl<M: Clone + 'static> Shared<M> {
    fn with(&self, tell: impl FnOnce(&mut Host<M>)) {
        if let Ok(mut host) = self.0.try_borrow_mut() {
            tell(&mut host);
        }
    }
}

impl<M: Clone + 'static> ApplicationHandler for Shared<M> {
    fn resumed(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.with(|host| host.resumed(event_loop));
    }

    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.with(|host| host.can_create_surfaces(event_loop));
    }

    fn device_event(&mut self, event_loop: &dyn ActiveEventLoop, device: Option<DeviceId>, event: DeviceEvent) {
        self.with(|host| host.device_event(event_loop, device, event));
    }

    fn destroy_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.with(|host| host.destroy_surfaces(event_loop));
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.with(|host| host.proxy_wake_up(event_loop));
    }

    fn window_event(&mut self, event_loop: &dyn ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.with(|host| host.window_event(event_loop, id, event));
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.with(|host| host.about_to_wait(event_loop));
    }
}
