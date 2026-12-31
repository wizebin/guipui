#[cfg(target_os = "ios")]
use std::cell::OnceCell;

#[cfg(target_os = "android")]
use jni::{jni_sig, jni_str};
#[cfg(target_os = "ios")]
use objc2::rc::Retained;
#[cfg(target_os = "ios")]
use objc2::{MainThreadMarker, MainThreadOnly};
#[cfg(target_os = "ios")]
use objc2_ui_kit::{
    UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UINotificationFeedbackGenerator, UINotificationFeedbackType,
    UISelectionFeedbackGenerator,
};

use crate::Buzz;
#[cfg(target_os = "android")]
use crate::phone::android::on_window;
#[cfg(target_arch = "wasm32")]
use crate::web::has;

/// Kept, as one that has been used a moment ago answers at once.
#[cfg(target_os = "ios")]
struct Generators {
    selection: Retained<UISelectionFeedbackGenerator>,
    impacts: [Retained<UIImpactFeedbackGenerator>; 3],
    notice: Retained<UINotificationFeedbackGenerator>,
}

#[cfg(target_os = "ios")]
impl Generators {
    #[expect(
        deprecated,
        reason = "what's to be used instead of `initWithStyle` came with iOS 17.5, and has to be given a view"
    )]
    fn new(main: MainThreadMarker) -> Generators {
        let impact = |style| UIImpactFeedbackGenerator::initWithStyle(UIImpactFeedbackGenerator::alloc(main), style);
        let styles = [UIImpactFeedbackStyle::Light, UIImpactFeedbackStyle::Medium, UIImpactFeedbackStyle::Heavy];
        Generators {
            selection: UISelectionFeedbackGenerator::new(main),
            impacts: styles.map(impact),
            notice: UINotificationFeedbackGenerator::new(main),
        }
    }

    fn buzz(&self, buzz: Buzz) {
        let notice = |kind| {
            self.notice.notificationOccurred(kind);
            self.notice.prepare();
        };
        let impact = |which: usize| {
            self.impacts[which].impactOccurred();
            self.impacts[which].prepare();
        };
        match buzz {
            Buzz::Tick => {
                self.selection.selectionChanged();
                self.selection.prepare();
            }
            Buzz::Tap => impact(0),
            Buzz::Bump => impact(1),
            Buzz::Thud => impact(2),
            Buzz::Success => notice(UINotificationFeedbackType::Success),
            Buzz::Warning => notice(UINotificationFeedbackType::Warning),
            Buzz::Failure => notice(UINotificationFeedbackType::Error),
        }
    }
}

#[cfg(target_os = "ios")]
pub fn buzz(buzz: Buzz) {
    thread_local! {
        static KEPT: OnceCell<Generators> = const { OnceCell::new() };
    }
    let Some(main) = MainThreadMarker::new() else { return };
    KEPT.with(|kept| kept.get_or_init(|| Generators::new(main)).buzz(buzz));
}

/// Out of `HapticFeedbackConstants`. These need no permission, as `Vibrator` does.
#[cfg(target_os = "android")]
fn constant(buzz: Buzz) -> i32 {
    match buzz {
        Buzz::Tick => 4,
        Buzz::Tap => 6,
        Buzz::Bump => 1,
        Buzz::Thud | Buzz::Warning => 0,
        Buzz::Success => 16,
        Buzz::Failure => 17,
    }
}

#[cfg(target_os = "android")]
pub fn buzz(buzz: Buzz) {
    on_window("buzz", move |env, window| {
        let view = env.call_method(window, jni_str!("getDecorView"), jni_sig!("()Landroid/view/View;"), &[])?.l()?;
        let given = [constant(buzz).into()];
        env.call_method(&view, jni_str!("performHapticFeedback"), jni_sig!("(I)Z"), &given)?.z().map(drop)
    });
}

/// In thousandths of a second. A browser says no more than how long.
#[cfg(target_arch = "wasm32")]
pub fn buzz(buzz: Buzz) {
    let lasts = match buzz {
        Buzz::Tick => 5,
        Buzz::Tap => 10,
        Buzz::Bump => 20,
        Buzz::Thud | Buzz::Success => 35,
        Buzz::Warning | Buzz::Failure => 60,
    };
    let navigator = web_sys::window().map(|window| window.navigator());
    if let Some(navigator) = navigator.filter(|navigator| has(navigator, "vibrate")) {
        navigator.vibrate_with_duration(lasts);
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_arch = "wasm32")))]
pub fn buzz(_buzz: Buzz) {}
