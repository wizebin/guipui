use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent,
    NSEventModifierFlags, NSEventType, NSImage, NSView,
};
use objc2_foundation::{NSArray, NSData, NSPoint, NSRect, NSURL};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

define_class!(
    // SAFETY: NSObject asks nothing of what's made from it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuipuiDragSource"]
    struct Source;

    unsafe impl NSObjectProtocol for Source {}

    unsafe impl NSDraggingSource for Source {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn allowed(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }
    }
);

pub fn carry(window: &dyn Window, paths: Vec<PathBuf>, picture: Vec<u8>) -> Result<(), &'static str> {
    let main = MainThreadMarker::new().ok_or("only the main thread can drag")?;
    let handle = window.window_handle().map_err(|_| "it has closed")?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return Err("it isn't AppKit's") };
    // SAFETY: winit hands out a live `NSView`, on the main thread, and the window outlives this call.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let holder = view.window().ok_or("it has closed")?;
    let pointer = holder.mouseLocationOutsideOfEventStream();
    let picture = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&picture)).ok_or("it has no picture")?;
    let size = picture.size();
    let within = view.convertPoint_fromView(pointer, None);
    let frame = NSRect::new(NSPoint::new(within.x - size.width * 0.5, within.y - size.height * 0.5), size);
    let items: Vec<Retained<NSDraggingItem>> = paths
        .iter()
        .filter_map(NSURL::from_file_path)
        .map(|place| {
            let writer = ProtocolObject::from_ref(&*place);
            let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
            // SAFETY: an image is one of the kinds of contents it takes.
            unsafe { item.setDraggingFrame_contents(frame, Some(&picture)) };
            item
        })
        .collect();
    let since = NSApplication::sharedApplication(main).currentEvent().map_or(0.0, |event| event.timestamp());
    // The one that began this has gone by now, and the system only starts from an event of a held button.
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDragged,
        pointer,
        NSEventModifierFlags::empty(),
        since,
        holder.windowNumber(),
        None,
        0,
        1,
        1.0,
    )
    .ok_or("the drag has no beginning")?;
    // SAFETY: NSObject's `init` takes nothing and gives back what it was called on.
    let source: Retained<Source> = unsafe { msg_send![super(Source::alloc(main).set_ivars(())), init] };
    view.beginDraggingSessionWithItems_event_source(
        &NSArray::from_retained_slice(&items),
        &event,
        ProtocolObject::from_ref(&*source),
    );
    Ok(())
}
