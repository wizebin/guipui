//! Views of the Mac's own, such as a web page, a map or a video, for [`native`](guipui::element::native) elements on a desk.
//!
//! ```ignore
//! struct Page(Retained<WKWebView>);
//!
//! impl MacView for Page {
//!     fn view(&self) -> &NSView {
//!         &self.0
//!     }
//!
//!     fn given(&mut self, address: &Data) {
//!         load(&self.0, &address.text());
//!     }
//! }
//!
//! fn main() {
//!     mac_view("web", |main, _teller| Page(new_page(main)));
//!     run_app(..);
//! }
//! ```

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use guipui::geometry::{Point, Rect};
use guipui::id::NodeId;
use guipui::native::{Data, Native, NativeView, native_at};
use guipui::paint::Color;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSEvent, NSEventModifierFlags, NSResponder, NSView, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use winit::window::Window;

use crate::Wake;
use crate::native::{APART, NativeError, answered};
use crate::proxy::Proxy;
use crate::system::macos::{layer_color, view as view_of};

/// A view there is for as long as its element is, and which is dropped with it.
pub trait MacView {
    /// The same one every time. guipui sets its frame, and its `nextKeyView`.
    fn view(&self) -> &NSView;

    /// What the element is given, at first and whenever that changes.
    fn given(&mut self, _data: &Data) {}

    /// From `Handle::call_view`. One that isn't answered is `NativeError::Missing`.
    fn asked(&mut self, _call: Call) {}

    /// As it comes into sight, and goes out of it. Stop a video in the second, and in `drop`.
    fn shown(&mut self, _shown: bool) {}
}

/// Tells an element's `on_told` of something, from any thread.
#[derive(Clone, Debug)]
pub struct Teller {
    view: u32,
}

impl Teller {
    pub fn tell(&self, name: &str, data: impl Into<Data>) {
        wake(Wake::MacView(Saying { view: self.view, name: name.to_owned(), data: data.into() }));
    }
}

/// Something asked of a view, to be answered now or later, from any thread.
#[derive(Debug)]
pub struct Call {
    number: u64,
    answered: bool,
    pub name: String,
    pub given: Data,
}

impl Call {
    pub fn answer(mut self, data: impl Into<Data>) {
        self.answered = true;
        answered(self.number, Ok(data.into()));
    }

    pub fn fail(mut self, why: impl Into<String>) {
        self.answered = true;
        answered(self.number, Err(NativeError::Failed(why.into())));
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        if !self.answered {
            answered(self.number, Err(NativeError::Missing));
        }
    }
}

#[derive(Debug)]
pub(crate) struct Saying {
    view: u32,
    pub name: String,
    pub data: Data,
}

type Makes = Rc<dyn Fn(MainThreadMarker, Teller) -> Box<dyn MacView>>;

thread_local! {
    static MAKES: RefCell<HashMap<Arc<str>, Makes>> = RefCell::default();
}
static NAMES: Mutex<Option<Arc<[Arc<str>]>>> = Mutex::new(None);
static PROXY: OnceLock<Proxy> = OnceLock::new();

/// Says what makes the view of each `native` element with this name. Call it before the application is run.
///
/// # Panics
/// Away from the main thread, where no view can be made.
pub fn mac_view<View: MacView + 'static>(name: &str, make: impl Fn(MainThreadMarker, Teller) -> View + 'static) {
    assert!(MainThreadMarker::new().is_some(), "views are made on the main thread");
    let makes: Makes = Rc::new(move |main, teller| Box::new(make(main, teller)));
    let names = MAKES.with_borrow_mut(|known| {
        known.insert(name.into(), makes);
        known.keys().cloned().collect()
    });
    *NAMES.lock().unwrap_or_else(PoisonError::into_inner) = Some(names);
}

/// Those there's something to make, or `None` in an application that has none.
pub(crate) fn names() -> Option<Arc<[Arc<str>]>> {
    NAMES.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(crate) fn hear(proxy: Proxy) {
    let _ = PROXY.set(proxy);
}

fn wake(wake: Wake) {
    if let Some(proxy) = PROXY.get() {
        let _ = proxy.send(wake);
    }
}

/// Whether there may be a view to do it.
pub(crate) fn ask(number: u64, name: &str, given: &Data) -> bool {
    let Some((view, name)) = name.strip_prefix(APART).and_then(|both| both.split_once(APART)) else { return false };
    if names().is_none() {
        return false;
    }
    let call = Call { number, answered: false, name: name.to_owned(), given: given.clone() };
    wake(Wake::AskMacView(view.to_owned(), call));
    true
}

/// Where each is now, and the view itself.
type Places = Rc<RefCell<Vec<(NativeView, Retained<NSView>)>>>;

struct Under {
    /// What the interface is drawn in.
    ours: Retained<NSView>,
}

struct Over {
    places: Places,
    /// How many of the system's points each of the interface's pixels is.
    zoom: Cell<f32>,
}

struct Edge {
    id: NodeId,
    forward: bool,
    passed: Rc<Cell<Option<Passed>>>,
}

/// Tab went off the end of a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Passed {
    pub from: NodeId,
    pub forward: bool,
}

define_class!(
    /// Has all of them in it, behind what's drawn.
    // SAFETY: `NSView` has nothing against being subclassed, and this has no `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Under]
    struct Room;

    impl Room {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// What a view doesn't scroll by is for what the element is in.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.ivars().ours.scrollWheel(event);
        }

        /// The system leaves these to an Edit menu, whose items may be the interface's own or not there.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // SAFETY: as `NSView` declares it.
            let done: bool = unsafe { msg_send![super(self), performKeyEquivalent: event] };
            done || self.edits(event)
        }
    }
);

impl Room {
    fn new(main: MainThreadMarker, ours: Retained<NSView>) -> Retained<Room> {
        let room = Room::alloc(main).set_ivars(Under { ours });
        // SAFETY: `NSView`'s own `init`.
        let room: Retained<Room> = unsafe { msg_send![super(room), init] };
        room.setWantsLayer(true);
        room
    }

    fn has_focus(&self) -> bool {
        focused_view(self).is_some_and(|focused| focused.isDescendantOf(self))
    }

    fn edits(&self, event: &NSEvent) -> bool {
        let held = event.modifierFlags() & NSEventModifierFlags::DeviceIndependentFlagsMask;
        let held = held & !NSEventModifierFlags::CapsLock;
        let shifted = NSEventModifierFlags::Command | NSEventModifierFlags::Shift;
        // With Command, some layouts have other letters.
        let letter = event.characters().map(|letters| letters.to_string().to_lowercase());
        let action: Sel = match letter.as_deref() {
            Some("z") if held == shifted => sel!(redo:),
            _ if held != NSEventModifierFlags::Command => return false,
            Some("x") => sel!(cut:),
            Some("c") => sel!(copy:),
            Some("v") => sel!(paste:),
            Some("a") => sel!(selectAll:),
            Some("z") => sel!(undo:),
            _ => return false,
        };
        // SAFETY: to whichever view has the focus and does it, with the sender these expect.
        self.has_focus()
            && unsafe { NSApplication::sharedApplication(self.mtm()).sendAction_to_from(action, None, Some(self)) }
    }
}

define_class!(
    /// Over what's drawn, and only there to give the pointer to the views behind it.
    // SAFETY: as `Room`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Over]
    struct Gate;

    impl Gate {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            self.under(point)
        }
    }
);

impl Gate {
    fn new(main: MainThreadMarker, places: Places) -> Retained<Gate> {
        let gate = Gate::alloc(main).set_ivars(Over { places, zoom: Cell::new(1.0) });
        // SAFETY: `NSView`'s own `init`.
        unsafe { msg_send![super(gate), init] }
    }

    fn under(&self, point: NSPoint) -> Option<Retained<NSView>> {
        // SAFETY: only looked at on the main thread.
        let around = unsafe { self.superview() }?;
        let (here, zoom) = (self.convertPoint_fromView(point, Some(&around)), self.ivars().zoom.get());
        let here = Point::new(here.x as f32 / zoom, here.y as f32 / zoom);
        let places = self.ivars().places.borrow();
        let at = native_at(places.iter().map(|(place, _)| place), here)?;
        let (_, view) = places.iter().find(|(place, _)| place.id == at.id)?;
        // SAFETY: as above.
        let clip = unsafe { view.superview() }?;
        view.hitTest(clip.convertPoint_fromView(point, Some(&around)))
    }
}

define_class!(
    /// Cuts a view off where nothing of it is to be seen, and shows it larger or smaller.
    // SAFETY: as `Room`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct Clip;

    impl Clip {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl Clip {
    fn new(main: MainThreadMarker) -> Retained<Clip> {
        let clip = Clip::alloc(main).set_ivars(());
        // SAFETY: `NSView`'s own `init`.
        let clip: Retained<Clip> = unsafe { msg_send![super(clip), init] };
        clip.setClipsToBounds(true);
        clip
    }
}

define_class!(
    /// Before and after each view, for Tab to land on as it leaves.
    // SAFETY: as `Room`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Edge]
    struct End;

    impl End {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeKeyView))]
        fn can_become_key_view(&self) -> bool {
            // The system looks for one to give the focus to as a view is hidden.
            !self.isHiddenOrHasHiddenAncestor()
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            let Edge { id, forward, passed } = self.ivars();
            passed.set(Some(Passed { from: *id, forward: *forward }));
            true
        }
    }
);

impl End {
    fn new(main: MainThreadMarker, edge: Edge) -> Retained<End> {
        let end = End::alloc(main).set_ivars(edge);
        // SAFETY: `NSView`'s own `init`.
        unsafe { msg_send![super(end), init] }
    }
}

struct Known {
    number: u32,
    native: Arc<Native>,
    key: Option<String>,
    made: Box<dyn MacView>,
    clip: Retained<Clip>,
    /// Where it was last put, and at what zoom.
    placed: Option<(Rect, Rect, f32, f32)>,
    shown: bool,
}

impl Drop for Known {
    fn drop(&mut self) {
        self.clip.removeFromSuperview();
    }
}

/// Those of one window.
#[derive(Default)]
pub(crate) struct MacViews {
    around: Option<(Retained<Room>, Retained<Gate>)>,
    known: HashMap<NodeId, Known>,
    places: Places,
    passed: Rc<Cell<Option<Passed>>>,
    /// The one with the focus, as both the system and the interface last had it.
    focused: Option<NodeId>,
}

fn focused_view(within: &NSView) -> Option<Retained<NSView>> {
    within.window()?.firstResponder()?.downcast::<NSView>().ok()
}

fn rect(from: Rect, zoom: f32) -> NSRect {
    let [x, y, width, height] = [from.x, from.y, from.width, from.height].map(|along| f64::from(along * zoom));
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

impl Known {
    fn new(
        main: MainThreadMarker,
        view: &NativeView,
        (room, passed): (&Room, &Rc<Cell<Option<Passed>>>),
    ) -> Option<Known> {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let makes = MAKES.with_borrow(|makes| makes.get(&*view.native.name).cloned())?;
        let number = LAST.fetch_add(1, Ordering::Relaxed);
        let mut made = makes(main, Teller { view: number });
        made.given(&view.native.given);
        let clip = Clip::new(main);
        let end = |forward: bool| End::new(main, Edge { id: view.id, forward, passed: passed.clone() });
        let (before, after) = (end(false), end(true));
        let theirs = made.view();
        clip.addSubview(&before);
        clip.addSubview(theirs);
        clip.addSubview(&after);
        // SAFETY: all of them are in the window together, and go together.
        unsafe {
            before.setNextKeyView(Some(theirs));
            theirs.setNextKeyView(Some(&after));
        }
        clip.setHidden(true);
        room.addSubview(&clip);
        let (native, key) = (view.native.clone(), view.key.clone());
        Some(Known { number, native, key, made, clip, placed: None, shown: false })
    }

    fn put(&mut self, view: &NativeView, zoom: f32) {
        let shown = !view.seen.is_empty();
        if shown != self.shown {
            self.shown = shown;
            self.clip.setHidden(!shown);
            self.made.shown(shown);
        }
        let place = (view.seen, view.rect, view.scale, zoom);
        if !shown || self.placed.replace(place) == Some(place) {
            return;
        }
        let NativeView { seen, rect: whole, scale, size, .. } = view;
        let own = zoom / scale.max(f32::EPSILON);
        self.clip.setFrame(rect(*seen, zoom));
        self.clip.setBounds(rect(Rect { x: 0.0, y: 0.0, ..*seen }, own));
        let corner = rect(Rect { x: whole.x - seen.x, y: whole.y - seen.y, ..*whole }, own).origin;
        let size = NSSize::new((size.width * zoom).into(), (size.height * zoom).into());
        self.made.view().setFrame(NSRect::new(corner, size));
    }
}

impl MacViews {
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// What anything else behind the interface goes under.
    pub fn lowest(&self) -> Option<&NSView> {
        self.around.as_ref().map(|(room, _)| &***room)
    }

    /// Before each frame is shown, so that they move with it.
    pub fn arrange(
        &mut self,
        window: &dyn Window,
        views: &[NativeView],
        focused: Option<NodeId>,
        (zoom, background): (f32, Color),
    ) {
        if views.is_empty() && self.known.is_empty() {
            return;
        }
        let (Some(ours), Some(main)) = (view_of(window), MainThreadMarker::new()) else { return };
        // SAFETY: only looked at on the main thread.
        let Some(outer) = (unsafe { ours.superview() }) else { return };
        let (room, gate) = self.around.get_or_insert_with(|| {
            let (room, gate) = (Room::new(main, ours.clone()), Gate::new(main, self.places.clone()));
            outer.addSubview_positioned_relativeTo(&room, NSWindowOrderingMode::Below, Some(&ours));
            outer.addSubview_positioned_relativeTo(&gate, NSWindowOrderingMode::Above, Some(&ours));
            for view in [&**room, &**gate] {
                let follows =
                    NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable;
                view.setAutoresizingMask(follows);
            }
            (room, gate)
        });
        gate.ivars().zoom.set(zoom);
        for view in [&***room, &***gate] {
            if view.frame() != ours.frame() {
                view.setFrame(ours.frame());
            }
        }
        // It's seen for a moment at the edge of a window that's being resized.
        if let Some(layer) = room.layer() {
            layer.setBackgroundColor(Some(&layer_color(background)));
        }

        self.known.retain(|id, known| views.iter().any(|view| view.id == *id && view.native.name == known.native.name));
        for view in views {
            if let Some(known) = self.known.get_mut(&view.id) {
                if known.native.given != view.native.given {
                    known.made.given(&view.native.given);
                }
                (known.native, known.key) = (view.native.clone(), view.key.clone());
            } else if let Some(known) = Known::new(main, view, (room, &self.passed)) {
                self.known.insert(view.id, known);
            }
        }
        for view in views {
            if let Some(known) = self.known.get_mut(&view.id) {
                known.put(view, zoom);
            }
        }
        let found = views.iter().filter_map(|view| {
            let known = self.known.get(&view.id)?;
            Some((view.clone(), Retained::from(known.made.view())))
        });
        *self.places.borrow_mut() = found.collect();
        self.give_focus(&ours, focused);
    }

    /// For a window that can't show them any more.
    pub fn clear(&mut self) {
        let Some((room, gate)) = self.around.take() else { return };
        if room.has_focus()
            && let Some(window) = room.window()
        {
            window.makeFirstResponder(Some(&room.ivars().ours));
        }
        room.removeFromSuperview();
        gate.removeFromSuperview();
        *self = MacViews::default();
    }

    fn give_focus(&mut self, ours: &NSView, focused: Option<NodeId>) {
        let wanted = focused.filter(|id| self.known.get(id).is_some_and(|known| known.shown));
        if std::mem::replace(&mut self.focused, wanted) == wanted {
            return;
        }
        let Some(window) = ours.window() else { return };
        let to = wanted.and_then(|id| self.known.get(&id)).map_or(ours, |known| known.made.view());
        if !focused_view(ours).is_some_and(|has| has.isDescendantOf(to)) {
            let to: &NSResponder = to;
            window.makeFirstResponder(Some(to));
        }
    }

    /// The one that the system has given the focus since this was last asked.
    pub fn newly_focused(&mut self, window: &dyn Window) -> Option<NodeId> {
        if self.known.is_empty() {
            return None;
        }
        let has = focused_view(&*view_of(window)?);
        let now = has.and_then(|has| {
            self.known.iter().find(|(_, known)| has.isDescendantOf(known.made.view())).map(|(id, _)| *id)
        });
        let new = now.filter(|_| now != self.focused);
        if new.is_some() {
            self.focused = new;
        }
        new
    }

    /// Whether Tab has gone off the end of one. The interface has the keyboard again then.
    pub fn passed(&mut self, window: &dyn Window) -> Option<Passed> {
        let passed = self.passed.take()?;
        let ours = view_of(window)?;
        self.focused = None;
        ours.window()?.makeFirstResponder(Some(&ours));
        Some(passed)
    }

    pub fn said_by(&self, saying: &Saying) -> Option<NodeId> {
        self.known.iter().find(|(_, known)| known.number == saying.view).map(|(id, _)| *id)
    }

    /// Gives the call back if there's no view with this key here.
    pub fn ask(&mut self, key: &str, call: Call) -> Option<Call> {
        match self.known.values_mut().find(|known| known.key.as_deref() == Some(key)) {
            Some(known) => {
                known.made.asked(call);
                None
            }
            None => Some(call),
        }
    }
}
