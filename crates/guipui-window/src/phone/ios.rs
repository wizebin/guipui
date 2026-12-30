use std::cell::{Cell, RefCell};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use dispatch2::MainThreadBound;
use guipui::geometry::{Insets, Point, Rect};
use guipui::paint::Color;
use guipui::platform::{self, Preferences};
use guipui::ui::edit::Typing;
use objc2::ffi::objc_msgSend;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{
    NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSPoint, NSRange, NSRect, NSSet, NSString, NSURL,
    NSValue,
};
use objc2_ui_kit::{
    NSValueUIGeometryExtensions, UIAccessibilityDarkerSystemColorsEnabled, UIAccessibilityIsReduceMotionEnabled,
    UIApplication, UIKeyboardFrameEndUserInfoKey, UIKeyboardType, UIKeyboardWillChangeFrameNotification,
    UIOpenURLContext, UIReturnKeyType, UIScene, UISceneConnectionOptions, UISceneDelegate, UISceneSession,
    UIScrollViewDelegate, UITextAutocapitalizationType, UITextAutocorrectionType, UITextInput, UITextPosition,
    UITextSpellCheckingType, UITextView, UITextViewDelegate, UITraitEnvironment, UIUserInterfaceStyle, UIView,
    UIWindowScene, UIWindowSceneDelegate,
};
use winit::event_loop::EventLoopProxy;
use winit::platform::ios::{ScreenEdge, StatusBarStyle, WindowExtIOS};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use crate::Wake;
use crate::link::Link;
use crate::phone::mirror::{Held, Mirror};
use crate::phone::native;
use crate::phone::{clock, is_light};
use crate::screen::Shared;
use crate::typed::Typed;

static PROXY: OnceLock<EventLoopProxy<Wake>> = OnceLock::new();

/// Neither the system's notifications nor its fields keep what they tell.
static HEARER: OnceLock<MainThreadBound<Retained<Keyboard>>> = OnceLock::new();

/// The top of the keyboard, in points from the top of the screen.
static KEYBOARD: AtomicU32 = AtomicU32::new(f32::MAX.to_bits());

fn wake(wake: Wake) {
    if let Some(proxy) = PROXY.get() {
        let _ = proxy.send_event(wake);
    }
}

fn follow_links(contexts: &NSSet<UIOpenURLContext>) {
    for address in contexts.iter().filter_map(|context| context.URL().absoluteString()) {
        wake(Wake::Link(Link::parse(&address.to_string())));
    }
}

define_class!(
    // SAFETY: NSObject asks nothing of what's made from it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    // What `UISceneDelegateClassName` says in the application's `Info.plist`.
    #[name = "GuipuiScene"]
    struct Scene;

    unsafe impl NSObjectProtocol for Scene {}

    unsafe impl UISceneDelegate for Scene {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn connected(&self, _scene: &UIScene, _session: &UISceneSession, options: &UISceneConnectionOptions) {
            // SAFETY: it only asks. There's none without a link, whatever Apple's headers promise.
            let contexts: Option<Retained<NSSet<UIOpenURLContext>>> = unsafe { msg_send![options, URLContexts] };
            if let Some(contexts) = contexts {
                follow_links(&contexts);
            }
        }

        #[unsafe(method(scene:openURLContexts:))]
        fn followed(&self, _scene: &UIScene, contexts: &NSSet<UIOpenURLContext>) {
            follow_links(contexts);
        }
    }

    unsafe impl UIWindowSceneDelegate for Scene {}
);

define_class!(
    // SAFETY: NSObject asks nothing of what's made from it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuipuiKeyboard"]
    struct Keyboard;

    unsafe impl NSObjectProtocol for Keyboard {}

    unsafe impl UIScrollViewDelegate for Keyboard {}

    unsafe impl UITextViewDelegate for Keyboard {
        #[unsafe(method(textViewDidChange:))]
        fn changed(&self, _area: &UITextView) {
            wake(Wake::Look);
        }

        #[unsafe(method(textViewDidChangeSelection:))]
        fn selected(&self, _area: &UITextView) {
            wake(Wake::Look);
        }
    }

    impl Keyboard {
        #[unsafe(method(moved:))]
        fn moved(&self, notification: &NSNotification) {
            let told: Option<Retained<NSDictionary>> = notification.userInfo();
            // SAFETY: a name that's the system's own.
            let name: &NSString = unsafe { UIKeyboardFrameEndUserInfoKey };
            let frame = told.and_then(|told| told.objectForKey(name)?.downcast::<NSValue>().ok());
            if let Some(frame) = frame {
                // SAFETY: what it holds is a rectangle.
                let top = unsafe { frame.CGRectValue() }.origin.y as f32;
                KEYBOARD.store(top.to_bits(), Ordering::Relaxed);
                wake(Wake::Look);
            }
        }
    }
);

define_class!(
    // SAFETY: a text view can be made from, and this has no `Drop`.
    #[unsafe(super(UITextView))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuipuiArea"]
    #[ivars = Cell<Option<NSPoint>>]
    struct Area;

    // Its text isn't laid out as what's drawn is, so where a sliding finger puts the caret isn't for it to say.
    impl Area {
        #[unsafe(method(beginFloatingCursorAtPoint:))]
        fn slides(&self, at: NSPoint) {
            self.ivars().set(Some(at));
            wake(Wake::Slid(None));
        }

        #[unsafe(method(updateFloatingCursorAtPoint:))]
        fn slid(&self, at: NSPoint) {
            if let Some(before) = self.ivars().replace(Some(at)) {
                wake(Wake::Slid(Some(Point::new((at.x - before.x) as f32, (at.y - before.y) as f32))));
            }
        }

        #[unsafe(method(endFloatingCursor))]
        fn let_go(&self) {
            self.ivars().set(None);
            wake(Wake::Slid(None));
        }

        // Asked for all the while, and once more as the finger lifts.
        #[unsafe(method_id(closestPositionToPoint:))]
        fn nearest(&self, _at: NSPoint) -> Option<Retained<UITextPosition>> {
            self.selectedTextRange().map(|range| range.end())
        }
    }
);

thread_local! {
    static WRITER: RefCell<Option<Writer>> = const { RefCell::new(None) };
}

/// The system's own field, unseen, for its keyboard to type in.
struct Writer {
    area: Retained<Area>,
    mirror: Mirror,
}

impl Writer {
    fn made(window: &Window, main: MainThreadMarker) -> Option<Writer> {
        let area = Area::alloc(main).set_ivars(Cell::new(None));
        // SAFETY: the `init` it has from what it's made from.
        let area: Retained<Area> = unsafe { msg_send![super(area), init] };
        area.setAlpha(0.0);
        // A finger is always for what's drawn.
        area.setUserInteractionEnabled(false);
        // SAFETY: the one that hears of it is kept for as long as there's an application.
        unsafe { area.setDelegate(HEARER.get().map(|hearer| ProtocolObject::from_ref(&**hearer.get(main)))) };
        view(window)?.addSubview(&area);
        Some(Writer { area, mirror: Mirror::default() })
    }

    /// It hands these on to something of its own, which objc2 takes for not having them.
    fn set(&self, setter: Sel, value: isize) {
        type Setter = unsafe extern "C-unwind" fn(*const Area, Sel, isize);
        // SAFETY: every setter it's given takes a whole number, or a BOOL that's read from the low end of one.
        unsafe {
            let send: Setter = std::mem::transmute(objc_msgSend as unsafe extern "C-unwind" fn());
            send(Retained::as_ptr(&self.area), setter, value);
        }
    }

    fn suit(&self, typing: &Typing) {
        let (capitals, corrects, checks) = if typing.verbatim {
            (UITextAutocapitalizationType::None, UITextAutocorrectionType::No, UITextSpellCheckingType::No)
        } else {
            (
                UITextAutocapitalizationType::Sentences,
                UITextAutocorrectionType::Default,
                UITextSpellCheckingType::Default,
            )
        };
        let keys = match typing.keyboard {
            platform::Keyboard::Words => UIKeyboardType::Default,
            platform::Keyboard::Number => UIKeyboardType::NumberPad,
            platform::Keyboard::Decimal => UIKeyboardType::DecimalPad,
            platform::Keyboard::Phone => UIKeyboardType::PhonePad,
            platform::Keyboard::Email => UIKeyboardType::EmailAddress,
            platform::Keyboard::Web => UIKeyboardType::URL,
        };
        let enter = if typing.multiline { UIReturnKeyType::Default } else { UIReturnKeyType::Done };
        self.set(sel!(setAutocapitalizationType:), capitals.0);
        self.set(sel!(setAutocorrectionType:), corrects.0);
        self.set(sel!(setSpellCheckingType:), checks.0);
        self.set(sel!(setReturnKeyType:), enter.0);
        self.set(sel!(setKeyboardType:), keys.0);
        self.set(sel!(setSecureTextEntry:), isize::from(typing.masked));
        // It only looks at them as it opens.
        self.area.reloadInputViews();
    }
}

/// Gives the keyboard what's in the field that has the focus, and shows or hides it as that changes.
#[expect(deprecated, reason = "what replaces it is only in the newest iOS")]
pub fn follow(window: &Window, typing: Option<Typing>) {
    let Some(main) = MainThreadMarker::new() else { return };
    // Its delegate is told of each change as it's made, and only wakes the application.
    WRITER.with_borrow_mut(|kept| {
        let Some(typing) = typing else {
            if let Some(writer) = kept.as_mut().filter(|writer| writer.mirror.following.is_some()) {
                writer.mirror.stop();
                writer.area.setText(None);
                writer.area.resignFirstResponder();
                // What it was in has the focus next, and winit's view opens a keyboard of its own.
                if let Some(view) = view(window) {
                    view.endEditing(true);
                }
            }
            return;
        };
        if kept.is_none() {
            *kept = Writer::made(window, main);
        }
        let Some(writer) = kept else { return };
        let told = writer.mirror.follow(&typing);
        if told.new {
            writer.suit(&typing);
        }
        if let Some(Held { text, selected: [start, end] }) = told.held {
            if writer.area.text().to_string() != text {
                writer.area.setText(Some(&NSString::from_str(&text)));
            }
            writer.area.setSelectedRange(NSRange::new(start as usize, (end - start) as usize));
        }
        if told.new {
            writer.area.becomeFirstResponder();
        }
    });
}

/// A press in the field brings the keyboard back after it was put away.
pub fn show_keyboard() {
    WRITER.with_borrow(|kept| {
        if let Some(writer) = kept.as_ref().filter(|writer| writer.mirror.following.is_some()) {
            writer.area.becomeFirstResponder();
        }
    });
}

#[expect(deprecated, reason = "what replaces it is only in the newest iOS")]
pub fn typed() -> Option<(Typed, bool)> {
    WRITER.with_borrow_mut(|kept| {
        let Writer { area, mirror } = kept.as_mut()?;
        let NSRange { location, length } = area.selectedRange();
        let selected = [location as u32, (location + length) as u32];
        mirror.typed(Held { text: area.text().to_string(), selected })
    })
}

pub fn has_views() -> bool {
    native::has_views()
}

/// Before the event loop is made, as the system looks for the scene's class while it starts.
pub fn prepare() {
    let _ = Scene::class();
}

pub fn hear(proxy: EventLoopProxy<Wake>) {
    let _ = PROXY.set(proxy);
    let Some(main) = MainThreadMarker::new() else { return };
    // SAFETY: NSObject's own `init`, and a method that takes the notification it's given.
    unsafe {
        let keyboard: Retained<Keyboard> = msg_send![Keyboard::alloc(main), init];
        let center = NSNotificationCenter::defaultCenter();
        center.addObserver_selector_name_object(
            &keyboard,
            sel!(moved:),
            Some(UIKeyboardWillChangeFrameNotification),
            None,
        );
        let _ = HEARER.set(MainThreadBound::new(keyboard, main));
    }
}

pub fn view(window: &Window) -> Option<Retained<UIView>> {
    let RawWindowHandle::UiKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    // SAFETY: winit's own view, which is there for as long as its window.
    unsafe { Retained::retain(handle.ui_view.as_ptr().cast()) }
}

/// winit makes windows that are in no scene, and those aren't shown.
pub fn opened(window: &Shared) {
    let (Some(main), Some(shown)) = (MainThreadMarker::new(), view(window).and_then(|view| view.window())) else {
        return;
    };
    let scenes = UIApplication::sharedApplication(main).connectedScenes();
    let Some(scene) = scenes.iter().find_map(|scene| scene.downcast::<UIWindowScene>().ok()) else { return };
    shown.setWindowScene(Some(&scene));
    shown.makeKeyAndVisible();
    clock::start(window, main);
}

/// In pixels.
pub fn safe_area(window: &Window) -> Insets {
    let Some(shown) = view(window).and_then(|view| view.window()) else { return Insets::ZERO };
    let (safe, scale) = (shown.safeAreaInsets(), window.scale_factor() as f32);
    Insets {
        top: safe.top as f32 * scale,
        right: safe.right as f32 * scale,
        bottom: safe.bottom as f32 * scale,
        left: safe.left as f32 * scale,
    }
}

/// Just where the clock and the camera are, in pixels. Only iOS 27.1 and later say.
pub fn covered(window: &Window) -> Vec<Rect> {
    let asked = sel!(reservedRegionsOfKind:);
    let (Some(view), Some(kinds)) = (view(window), AnyClass::get(c"UIViewReservedRegionKind")) else {
        return Vec::new();
    };
    if !view.respondsToSelector(asked) {
        return Vec::new();
    }
    // SAFETY: as Apple's `UIViewReservedRegion.h` has them.
    let regions: Retained<NSArray<AnyObject>> = unsafe {
        let kind: Retained<AnyObject> = msg_send![kinds, occlusionRegionKind];
        msg_send![&view, reservedRegionsOfKind: &*kind]
    };
    let scale = window.scale_factor() as f32;
    let frames = regions.iter().map(|region| -> NSRect { unsafe { msg_send![&region, frame] } });
    let pixels = frames.map(|frame| {
        let [x, y, width, height] = [frame.origin.x, frame.origin.y, frame.size.width, frame.size.height];
        Rect::new(x as f32 * scale, y as f32 * scale, width as f32 * scale, height as f32 * scale)
    });
    pixels.collect()
}

/// How much of the window it covers, in pixels.
pub fn keyboard(window: &Window) -> f32 {
    let height = view(window).map_or(0.0, |view| view.bounds().size.height as f32);
    (height - f32::from_bits(KEYBOARD.load(Ordering::Relaxed))).max(0.0) * window.scale_factor() as f32
}

pub fn is_dark(window: &Window) -> Option<bool> {
    // SAFETY: it only asks.
    let style = view(window).map(|view| unsafe { view.traitCollection().userInterfaceStyle() });
    style.filter(|style| *style != UIUserInterfaceStyle::Unspecified).map(|style| style == UIUserInterfaceStyle::Dark)
}

pub fn preferences(window: &Window) -> Preferences {
    Preferences {
        dark: is_dark(window),
        less_motion: UIAccessibilityIsReduceMotionEnabled(),
        more_contrast: UIAccessibilityDarkerSystemColorsEnabled(),
        double_click: None,
    }
}

pub fn show_clock_on(window: &Window, background: Color) {
    let style = if is_light(background) { StatusBarStyle::DarkContent } else { StatusBarStyle::LightContent };
    window.set_preferred_status_bar_style(style);
}

/// Hides the clock, and has a swipe from an edge be the application's own the first time, as a thumb at play makes many.
pub fn fill_screen(window: &Window, full: bool) {
    window.set_prefers_status_bar_hidden(full);
    let edges = if full { ScreenEdge::ALL } else { ScreenEdge::NONE };
    window.set_preferred_screen_edges_deferring_system_gestures(edges);
}

pub fn visit(address: &str) {
    let (Some(main), Some(url)) = (MainThreadMarker::new(), NSURL::URLWithString(&NSString::from_str(address))) else {
        return log::warn!("{address} couldn't be opened");
    };
    // SAFETY: there are no options for it to get wrong.
    unsafe {
        UIApplication::sharedApplication(main).openURL_options_completionHandler(&url, &NSDictionary::new(), None);
    }
}

/// Starts the application, for its `main.swift` or `main.m` to call. It never comes back.
///
/// ```ignore
/// guipui_window::phone_main!(your_crate::run);
/// ```
#[macro_export]
macro_rules! phone_main {
    ($run:path) => {
        #[unsafe(no_mangle)]
        extern "C" fn guipui_main() {
            $crate::phone::run($run);
        }
    };
}
