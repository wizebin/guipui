//! Draws as often as the display can show it, and all the while that something of the system's own is scrolling.

use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use dispatch2::MainThreadBound;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_core_foundation::{
    CFRunLoop, CFRunLoopActivity, CFRunLoopMode, CFRunLoopObserver, CFRunLoopRunResult, kCFRunLoopDefaultMode,
};
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange};
use objc2_ui_kit::UITrackingRunLoopMode;

use crate::screen::Shared;

/// Long enough for the run loop to go to sleep once, which is when winit does what it has to.
const A_TURN: f64 = 0.000_1;

static CLOCK: OnceLock<MainThreadBound<Retained<CADisplayLink>>> = OnceLock::new();
static WANTED: AtomicBool = AtomicBool::new(true);

define_class!(
    // SAFETY: NSObject asks nothing of what's made from it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuipuiBeat"]
    #[ivars = Shared]
    struct Beat;

    unsafe impl NSObjectProtocol for Beat {}

    impl Beat {
        #[unsafe(method(beat:))]
        fn beat(&self, clock: &CADisplayLink) {
            if WANTED.swap(false, Ordering::Relaxed) {
                self.ivars().request_redraw();
            } else {
                clock.setPaused(true);
            }
        }
    }
);

/// Has the window drawn at the display's next beat.
pub fn draw_next() {
    WANTED.store(true, Ordering::Relaxed);
    if let Some((clock, main)) = CLOCK.get().zip(MainThreadMarker::new()) {
        clock.get(main).setPaused(false);
    }
}

/// winit only listens in the run loop's usual mode, and there's another for as long as a view of the system's scrolls.
unsafe extern "C-unwind" fn give_winit_a_turn(
    _: *mut CFRunLoopObserver,
    _: CFRunLoopActivity,
    _: *mut std::ffi::c_void,
) {
    // SAFETY: it's only a name.
    let ended = CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, A_TURN, false);
    // Meant for the loop around it, which UIKit stops to leave its mode.
    if ended == CFRunLoopRunResult::Stopped
        && let Some(all) = CFRunLoop::main()
    {
        all.stop();
    }
}

pub fn start(window: &Shared, main: MainThreadMarker) {
    let beat = Beat::alloc(main).set_ivars(window.clone());
    // SAFETY: the method is there and takes the clock, which keeps what it tells. The names are only names, and an observer
    // needs no context.
    unsafe {
        let beat: Retained<Beat> = msg_send![super(beat), init];
        let clock = CADisplayLink::displayLinkWithTarget_selector(&beat, sel!(beat:));
        clock.setPreferredFrameRateRange(CAFrameRateRange::new(80.0, 120.0, 120.0));
        clock.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes);
        let _ = CLOCK.set(MainThreadBound::new(clock, main));
        let asleep = CFRunLoopActivity::BeforeWaiting.0;
        let turns = CFRunLoopObserver::new(None, asleep, true, 0, Some(give_winit_a_turn), ptr::null_mut());
        let scrolling: &CFRunLoopMode = (&*ptr::from_ref(UITrackingRunLoopMode).cast::<CFRunLoopMode>()) as _;
        if let Some(all) = CFRunLoop::main() {
            all.add_observer(turns.as_deref(), Some(scrolling));
        }
    }
}
