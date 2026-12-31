//! Windows that float over the desktop, and pressing through them.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::Once;

use block2::RcBlock;
use guipui::geometry::Point;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{ClassType, MainThreadMarker, ffi, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSEventType, NSPanel, NSRunningApplication, NSView, NSWindow,
    NSWindowCollectionBehavior,
};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
use winit::window::Window;

use crate::proxy::Proxy;
use crate::system::macos::view;
use crate::{Wake, Window as Settings};

/// How near the pointer has to come for it to matter to a window, as it may be moving fast.
const NEAR: f64 = 64.0;

fn window_of(window: &dyn Window) -> Option<Retained<NSWindow>> {
    view(window)?.window()
}

/// winit's view can be typed in, so any press gives its panel the keyboard. This has only a field ask for it. The class is
/// every window's, so those that aren't such panels answer as `NSView` does.
fn leave_keyboard(class: &AnyClass) {
    static TOLD: Once = Once::new();
    extern "C-unwind" fn needs_keyboard(view: *mut AnyObject, _asked: Sel) -> Bool {
        // SAFETY: AppKit asks this of a live view, on the main thread, and the class is one of its views.
        let view = unsafe { &*view.cast::<NSView>() };
        let window = view.window();
        let panel = window.as_ref().and_then(|window| window.downcast_ref::<NSPanel>());
        if panel.is_some_and(|panel| panel.becomesKeyOnlyIfNeeded()) {
            return Bool::NO;
        }
        // SAFETY: `NSView` has this, and is the view's superclass.
        unsafe { msg_send![super(view, NSView::class()), needsPanelToBecomeKey] }
    }
    TOLD.call_once(|| {
        let answer: extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool = needs_keyboard;
        let kinds = if cfg!(target_arch = "aarch64") { c"B@:" } else { c"c@:" };
        // SAFETY: that's how AppKit declares it, and adding does nothing if the class has one of its own.
        unsafe {
            let answer = std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool, Imp>(answer);
            let class = std::ptr::from_ref(class).cast_mut();
            let _ = ffi::class_addMethod(class, sel!(needsPanelToBecomeKey), answer, kinds.as_ptr());
        }
    });
}

/// One that leaves the focus has to have been made a panel. None may have been shown.
pub fn settle(window: &dyn Window, settings: &Settings) {
    let Some((view, shown)) = view(window).zip(window_of(window)) else { return };
    if settings.every_desktop {
        shown.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenNone
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
    }
    if !settings.takes_focus {
        leave_keyboard(view.class());
        shown.setHidesOnDeactivate(false);
        if let Some(panel) = shown.downcast_ref::<NSPanel>() {
            panel.setBecomesKeyOnlyIfNeeded(true);
        }
    }
}

/// Shows it, and leaves the application that's in front there.
pub fn show(window: &dyn Window) {
    if let Some(shown) = window_of(window) {
        shown.orderFrontRegardless();
    }
}

/// Has what's typed go to it, though another application stays in front.
pub fn take_keyboard(window: &dyn Window) {
    let Some((view, shown)) = view(window).zip(window_of(window)) else { return };
    // A press gives this to a view only if that needs the keyboard, which `leave_keyboard` has it say it doesn't.
    shown.makeFirstResponder(Some(&view));
    if !shown.isKeyWindow() {
        shown.makeKeyWindow();
    }
}

/// Gives what's typed back to the application in front.
pub fn return_keyboard(window: &dyn Window) {
    let Some(main) = MainThreadMarker::new() else { return };
    if !is_in_front() && window_of(window).is_some_and(|shown| shown.isKeyWindow()) {
        NSApplication::sharedApplication(main).deactivate();
    }
}

/// Where the pointer is in the window, in pixels, if it's shown and that's over it at all.
pub fn pointer_in(window: &dyn Window) -> Option<Point> {
    let view = view(window)?;
    let shown = view.window().filter(|shown| shown.isOnActiveSpace())?;
    let at = view.convertPoint_fromView(shown.mouseLocationOutsideOfEventStream(), None);
    let size = view.bounds().size;
    let scale = window.scale_factor();
    let inside = at.x >= 0.0 && at.y >= 0.0 && at.x < size.width && at.y < size.height;
    inside.then(|| Point::new((at.x * scale) as f32, (at.y * scale) as f32))
}

/// Whether a press where the pointer is would go to this window. It wouldn't to one that lets the pointer through.
pub fn is_topmost(window: &dyn Window) -> bool {
    let Some((main, shown)) = MainThreadMarker::new().zip(window_of(window)) else { return false };
    NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSEvent::mouseLocation(), 0, main) == shown.windowNumber()
}

/// `NSApplication` says it's active whenever a panel of its own has the keyboard.
pub fn is_in_front() -> bool {
    NSRunningApplication::currentApplication().isActive()
}

/// Keeps the system from slowing this application's timers while it's on, as it may for one that isn't in front. The Mac can
/// still sleep.
#[derive(Default)]
pub struct Awake(Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>);

impl Awake {
    pub fn set(&mut self, on: bool) {
        if on && self.0.is_none() {
            let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical;
            let why = NSString::from_str("The pointer is over a window");
            self.0 = Some(NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &why));
        } else if !on && let Some(activity) = self.0.take() {
            // SAFETY: it's what the system gave for this, and is only given back once.
            unsafe { NSProcessInfo::processInfo().endActivity(&activity) };
        }
    }
}

pub fn is_pressing() -> bool {
    NSEvent::pressedMouseButtons() != 0
}

/// Wakes the event loop as the pointer moves by a window that's pressed through, and as another application is pressed,
/// as neither is told to a window itself. For as long as it's kept.
pub struct Watch {
    monitor: Option<Retained<AnyObject>>,
}

thread_local! {
    /// The numbers of the windows, by which the system knows them.
    static WATCHED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

pub fn watch<'window>(windows: impl Iterator<Item = &'window dyn Window>) {
    let numbers = windows.filter_map(window_of).map(|shown| shown.windowNumber()).collect();
    WATCHED.with_borrow_mut(|watched| *watched = numbers);
}

pub fn is_near() -> bool {
    let Some(main) = MainThreadMarker::new() else { return false };
    let (application, at) = (NSApplication::sharedApplication(main), NSEvent::mouseLocation());
    WATCHED.with_borrow(|watched| {
        watched.iter().filter_map(|number| application.windowWithWindowNumber(*number)).any(|shown| {
            if !shown.isOnActiveSpace() {
                return false;
            }
            let frame = shown.frame();
            let (left, bottom) = (frame.origin.x - NEAR, frame.origin.y - NEAR);
            let (right, top) = (left + frame.size.width + 2.0 * NEAR, bottom + frame.size.height + 2.0 * NEAR);
            (left..right).contains(&at.x) && (bottom..top).contains(&at.y)
        })
    })
}

impl Watch {
    pub fn new(proxy: Proxy) -> Watch {
        let moved = RcBlock::new(move |event: NonNull<NSEvent>| {
            // SAFETY: the system's own, for as long as this runs.
            let kind = unsafe { event.as_ref() }.r#type();
            if [NSEventType::LeftMouseDown, NSEventType::RightMouseDown, NSEventType::OtherMouseDown].contains(&kind) {
                proxy.send(Wake::PressedElsewhere).ok();
            } else if is_near() {
                proxy.send(Wake::Look).ok();
            }
        });
        let kinds = NSEventMask::MouseMoved
            | NSEventMask::LeftMouseDown
            | NSEventMask::RightMouseDown
            | NSEventMask::OtherMouseDown
            | NSEventMask::LeftMouseDragged
            | NSEventMask::LeftMouseUp;
        Watch { monitor: NSEvent::addGlobalMonitorForEventsMatchingMask_handler(kinds, &moved) }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(monitor) = &self.monitor {
            // SAFETY: it's what the system gave for this.
            unsafe { NSEvent::removeMonitor(monitor) };
        }
    }
}
