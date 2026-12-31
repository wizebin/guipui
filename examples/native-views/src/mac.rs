//! The page on a Mac.

use std::ffi::c_void;
use std::ptr::null_mut;

use guipui::native::Data;
use guipui_window::mac_view::{Call, MacView, Teller};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::{
    NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration, NSString, NSURL, NSURLRequest,
    ns_string,
};
use objc2_web_kit::WKWebView;

struct Titled {
    page: Retained<WKWebView>,
    teller: Teller,
}

define_class!(
    // SAFETY: `NSObject` has nothing against being subclassed, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Titled]
    struct Title;

    impl Title {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(&self, _path: Option<&NSString>, _of: Option<&AnyObject>, _how: Option<&AnyObject>, _: *mut c_void) {
            let Titled { page, teller } = self.ivars();
            // SAFETY: a plain getter, on the main thread.
            let title = unsafe { page.title() };
            teller.tell("title", title.map(|title| title.to_string()).unwrap_or_default());
        }
    }
);

pub struct Page {
    page: Retained<WKWebView>,
    title: Retained<Title>,
}

impl Page {
    pub fn new(main: MainThreadMarker, teller: Teller) -> Page {
        // SAFETY: on the main thread, with `NSObject`'s own `init`. The title is followed until this is dropped.
        unsafe {
            let page = WKWebView::new(main);
            page.setAllowsBackForwardNavigationGestures(true);
            let title = Title::alloc(main).set_ivars(Titled { page: page.clone(), teller });
            let title: Retained<Title> = msg_send![super(title), init];
            page.addObserver_forKeyPath_options_context(
                &title,
                ns_string!("title"),
                NSKeyValueObservingOptions::empty(),
                null_mut(),
            );
            Page { page, title }
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // SAFETY: it was added as this was made.
        unsafe { self.page.removeObserver_forKeyPath(&self.title, ns_string!("title")) };
    }
}

impl MacView for Page {
    fn view(&self) -> &NSView {
        &self.page
    }

    fn given(&mut self, page: &Data) {
        let Some(address) = NSURL::URLWithString(ns_string!("https://example.com/")) else { return };
        let asks = NSURLRequest::requestWithURL(&address);
        // SAFETY: on the main thread.
        unsafe { self.page.loadSimulatedRequest_responseHTMLString(&asks, &NSString::from_str(&page.text())) };
    }

    fn asked(&mut self, call: Call) {
        // SAFETY: on the main thread.
        unsafe {
            match call.name.as_str() {
                "reload" => drop(self.page.reload()),
                "back" => drop(self.page.goBack()),
                _ => return,
            }
        }
        call.answer("");
    }
}
