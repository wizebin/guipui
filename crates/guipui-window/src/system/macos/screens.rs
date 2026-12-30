use std::ptr::NonNull;

use block2::RcBlock;
use guipui::geometry::Insets;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{NSApplicationDidChangeScreenParametersNotification, NSScreen};
use objc2_foundation::{NSNotification, NSNotificationCenter};
use winit::monitor::MonitorHandle;
use winit::platform::macos::MonitorHandleExtMacOS;

use crate::Wake;
use crate::proxy::Proxy;

/// What the menu bar and the Dock keep of each edge.
pub fn kept(monitor: &MonitorHandle) -> Insets {
    // SAFETY: winit hands out a screen it holds for us, on the main thread.
    let screen: Option<Retained<NSScreen>> =
        monitor.ns_screen().and_then(|screen| unsafe { Retained::retain(screen.cast()) });
    let Some(screen) = screen else { return Insets::ZERO };
    let (all, free) = (screen.frame(), screen.visibleFrame());
    let [top, bottom] = [all, free].map(|area| area.origin.y + area.size.height);
    Insets {
        left: (free.origin.x - all.origin.x) as f32,
        top: (top - bottom) as f32,
        right: ((all.origin.x + all.size.width) - (free.origin.x + free.size.width)) as f32,
        bottom: (free.origin.y - all.origin.y) as f32,
    }
}

/// Wakes the event loop as displays come, go, move or change, for as long as it's kept.
pub struct Changes {
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Changes {
    pub fn hear(proxy: Proxy) -> Changes {
        let changed = RcBlock::new(move |_note: NonNull<NSNotification>| {
            proxy.send(Wake::Look).ok();
        });
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: a constant of the system's, and the block can be called from any thread.
        let observer = unsafe {
            let name = Some(NSApplicationDidChangeScreenParametersNotification);
            center.addObserverForName_object_queue_usingBlock(name, None, None, &changed)
        };
        Changes { observer }
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        // SAFETY: it's what the system gave for this.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver((*self.observer).as_ref()) };
    }
}
