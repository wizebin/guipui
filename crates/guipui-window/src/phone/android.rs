use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard, Once, PoisonError};

use android_activity::input::{ImeOptions, InputType, TextInputAction, TextInputState, TextSpan};
use android_activity::ndk::configuration::UiModeNight;
use android_activity::{AndroidApp, InsetType};
use android_system_properties::AndroidSystemProperties;
#[cfg(feature = "controllers")]
use guipui::geometry::Point;
use guipui::geometry::{Insets, Rect};
use guipui::native::Data;
use guipui::paint::Color;
use guipui::platform::{Keyboard, Preferences};
use guipui::ui::edit::Typing;
use guipui_host::phone::java::{ask, words};
use jni::errors::LogErrorAndDefault;
use jni::objects::{JByteArray, JClass, JFloatArray, JObject, JString};
use jni::refs::LoaderContext;
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, EnvUnowned, jni_sig, jni_str};
use winit::window::Window;

use crate::link::Link;
use crate::native::{NativeError, answered, told};
#[cfg(feature = "controllers")]
use crate::pad::reader::tell as tell_pad;
use crate::pad::told::Told;
#[cfg(feature = "controllers")]
use crate::pad::{Pad, PadButton};
use crate::phone::is_light;
use crate::phone::mirror::{Held, Mirror};
use crate::phone::views::{self, Tell};
use crate::typed::Typed;

/// What Android starts an application with.
pub type Activity = AndroidApp;

static ACTIVITY: Mutex<Option<Activity>> = Mutex::new(None);
static MIRROR: LazyLock<Mutex<Mirror>> = LazyLock::new(Mutex::default);

/// `APPEARANCE_LIGHT_STATUS_BARS` and `APPEARANCE_LIGHT_NAVIGATION_BARS`.
const DARK_LETTERS: i32 = 8 | 16;

/// `WindowInsets.Type.systemBars()`, and `BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE`.
const SYSTEM_BARS: i32 = 1 | 2 | 4;
const BARS_BACK_BY_SWIPE: i32 = 2;

/// `IMPORTANT_FOR_ACCESSIBILITY_NO`.
const NOT_FOR_READERS: i32 = 2;

/// In the order of their bits in `Guipui.kt`.
#[cfg(feature = "controllers")]
const BUTTONS: [PadButton; 17] = [
    PadButton::South,
    PadButton::East,
    PadButton::West,
    PadButton::North,
    PadButton::Up,
    PadButton::Down,
    PadButton::Left,
    PadButton::Right,
    PadButton::LeftShoulder,
    PadButton::RightShoulder,
    PadButton::LeftTrigger,
    PadButton::RightTrigger,
    PadButton::LeftStick,
    PadButton::RightStick,
    PadButton::Select,
    PadButton::Start,
    PadButton::Home,
];

/// `MATCH_PARENT`.
const FILLING: i32 = -1;

fn lock<Value>(shared: &'static Mutex<Value>) -> MutexGuard<'static, Value> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn activity() -> Option<Activity> {
    lock(&ACTIVITY).clone()
}

#[doc(hidden)]
pub fn began(activity: Activity) {
    *lock(&ACTIVITY) = Some(activity);
}

/// Asks something of the activity itself, where the application's context won't do.
fn ask_activity<Answer>(
    what: &str,
    question: impl FnOnce(&mut Env, &JObject) -> Result<Answer, jni::errors::Error>,
) -> Option<Answer> {
    let activity = activity()?;
    ask(what, |env, _| {
        // SAFETY: a reference of the activity's that's only looked at, while `activity` keeps it.
        let own = unsafe { JObject::from_raw(env, activity.activity_as_ptr().cast()) };
        question(env, &own)
    })
}

/// Does something to the activity's own window, on the thread that made it, as no other may.
pub fn on_window(
    what: &'static str,
    change: impl FnOnce(&mut Env, &JObject) -> Result<(), jni::errors::Error> + Send + 'static,
) {
    let Some(activity) = activity() else { return };
    let kept = activity.clone();
    activity.run_on_java_main_thread(Box::new(move || {
        ask(what, |env, _| {
            // SAFETY: a reference of the activity's that's only looked at, while `kept` keeps it.
            let own = unsafe { JObject::from_raw(env, kept.activity_as_ptr().cast()) };
            let window = env.call_method(&own, jni_str!("getWindow"), jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
            change(env, &window)
        });
    }));
}

/// An emulator says it has Vulkan, and stops for good at the first thing that's drawn with it.
pub fn is_emulator() -> bool {
    AndroidSystemProperties::new().get("ro.boot.qemu").is_some_and(|said| said == "1")
}

/// In pixels.
pub fn safe_area(_window: &dyn Window) -> Insets {
    let Some(activity) = activity() else { return Insets::ZERO };
    let kinds = [InsetType::SystemBars, InsetType::DisplayCutout];
    kinds.into_iter().filter_map(|kind| activity.window_insets(kind)).fold(Insets::ZERO, |most, edges| Insets {
        top: most.top.max(edges.top as f32),
        right: most.right.max(edges.right as f32),
        bottom: most.bottom.max(edges.bottom as f32),
        left: most.left.max(edges.left as f32),
    })
}

/// How much of the window it covers, in pixels.
pub fn keyboard(_window: &dyn Window) -> f32 {
    activity().and_then(|activity| activity.window_insets(InsetType::Ime)).map_or(0.0, |edges| edges.bottom as f32)
}

pub fn is_dark(_window: &dyn Window) -> Option<bool> {
    match activity()?.config().ui_mode_night() {
        UiModeNight::Yes => Some(true),
        UiModeNight::No => Some(false),
        _ => None,
    }
}

pub fn preferences(window: &dyn Window) -> Preferences {
    let speed = ask("say how fast it moves things", |env, context| {
        let signature = jni_sig!("()Landroid/content/ContentResolver;");
        let settings = env.call_method(context, jni_str!("getContentResolver"), signature, &[])?.l()?;
        let name = env.new_string("animator_duration_scale")?;
        let class = jni_str!("android/provider/Settings$Global");
        let signature = jni_sig!("(Landroid/content/ContentResolver;Ljava/lang/String;F)F");
        let given = [(&settings).into(), (&name).into(), 1.0_f32.into()];
        env.call_static_method(class, jni_str!("getFloat"), signature, &given)?.f()
    });
    Preferences { dark: is_dark(window), less_motion: speed == Some(0.0), ..Preferences::default() }
}

pub fn show_clock_on(_window: &dyn Window, background: Color) {
    let light = is_light(background);
    on_window("colour the clock", move |env, window| {
        let signature = jni_sig!("()Landroid/view/WindowInsetsController;");
        let bars = env.call_method(window, jni_str!("getInsetsController"), signature, &[])?.l()?;
        let shown = if light { DARK_LETTERS } else { 0 };
        let given = [shown.into(), DARK_LETTERS.into()];
        env.call_method(&bars, jni_str!("setSystemBarsAppearance"), jni_sig!("(II)V"), &given)?.v()
    });
}

/// Hides the system's clock and buttons, which a swipe from an edge has back for a moment.
pub fn fill_screen(_window: &dyn Window, full: bool) {
    on_window("fill the screen", move |env, window| {
        let signature = jni_sig!("()Landroid/view/WindowInsetsController;");
        let bars = env.call_method(window, jni_str!("getInsetsController"), signature, &[])?.l()?;
        let back_by_swipe = [BARS_BACK_BY_SWIPE.into()];
        env.call_method(&bars, jni_str!("setSystemBarsBehavior"), jni_sig!("(I)V"), &back_by_swipe)?.v()?;
        let done = if full { jni_str!("hide") } else { jni_str!("show") };
        env.call_method(&bars, done, jni_sig!("(I)V"), &[SYSTEM_BARS.into()])?.v()
    });
}

/// The box around what a screen reader is on is drawn in the activity's own window, which Android leaves out wherever
/// all that's there is a surface behind it. A view with nothing in it counts as something, and puts it back.
pub fn show_reader_box() {
    static SHOWN: Once = Once::new();
    let Some(activity) = activity() else { return };
    let kept = activity.clone();
    SHOWN.call_once(|| {
        activity.run_on_java_main_thread(Box::new(move || {
            ask("show where a screen reader is", |env, _| {
                // SAFETY: a reference of the activity's that's only looked at, while `kept` keeps it.
                let own = unsafe { JObject::from_raw(env, kept.activity_as_ptr().cast()) };
                let signature = jni_sig!("(Landroid/content/Context;)V");
                let cover = env.new_object(jni_str!("android/view/View"), signature, &[(&own).into()])?;
                env.call_method(&cover, jni_str!("setWillNotDraw"), jni_sig!("(Z)V"), &[false.into()])?;
                let hidden = [NOT_FOR_READERS.into()];
                env.call_method(&cover, jni_str!("setImportantForAccessibility"), jni_sig!("(I)V"), &hidden)?;
                let class = jni_str!("android/view/ViewGroup$LayoutParams");
                let filling = [FILLING.into(), FILLING.into()];
                let size = env.new_object(class, jni_sig!("(II)V"), &filling)?;
                let signature = jni_sig!("(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V");
                let given = [(&cover).into(), (&size).into()];
                env.call_method(&own, jni_str!("addContentView"), signature, &given)?.v()
            });
        }));
    });
}

pub fn visit(address: &str) {
    ask_activity("open a link", |env, activity| {
        let address = env.new_string(address)?;
        let signature = jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;");
        let place =
            env.call_static_method(jni_str!("android/net/Uri"), jni_str!("parse"), signature, &[(&address).into()]);
        let (place, view) = (place?.l()?, env.new_string("android.intent.action.VIEW")?);
        let signature = jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V");
        let class = jni_str!("android/content/Intent");
        let intent = env.new_object(class, signature, &[(&view).into(), (&place).into()])?;
        let signature = jni_sig!("(Landroid/content/Intent;)V");
        env.call_method(activity, jni_str!("startActivity"), signature, &[(&intent).into()])?.v()
    });
}

/// The link it was started or come back to with, once.
pub fn followed() -> Option<Link> {
    let address = ask_activity("say what link was followed", |env, activity| {
        let signature = jni_sig!("()Landroid/content/Intent;");
        let intent = env.call_method(activity, jni_str!("getIntent"), signature, &[])?.l()?;
        if intent.is_null() {
            return Ok(None);
        }
        let place = env.call_method(&intent, jni_str!("getData"), jni_sig!("()Landroid/net/Uri;"), &[])?.l()?;
        let address = words(env, &place)?;
        if address.is_some() {
            let signature = jni_sig!("(Landroid/net/Uri;)Landroid/content/Intent;");
            env.call_method(&intent, jni_str!("setData"), signature, &[(&JObject::null()).into()])?;
        }
        Ok(address)
    });
    address.flatten().map(|address| Link::parse(&address))
}

/// As Back does where there's nothing left to go back to.
pub fn leave() {
    ask_activity("be left", |env, activity| {
        env.call_method(activity, jni_str!("moveTaskToBack"), jni_sig!("(Z)Z"), &[true.into()])?.z()
    });
}

fn hold(activity: &Activity, held: Held) {
    let [start, end] = held.selected.map(|end| end as usize);
    let selection = TextSpan { start, end };
    activity.set_text_input_state(TextInputState { text: held.text, selection, compose_region: None });
}

/// It has them all in what's kept clear of.
pub fn covered(_window: &dyn Window) -> Vec<Rect> {
    Vec::new()
}

/// Gives the keyboard what's in the field that has the focus, and shows or hides it as that changes.
pub fn follow(typing: Option<Typing>, native: bool) {
    let Some(activity) = activity() else { return };
    let mirror = &mut *lock(&MIRROR);
    let Some(typing) = typing else {
        if mirror.stop() {
            hold(&activity, Held::default());
            if !native {
                activity.hide_soft_input(false);
            }
        }
        return;
    };
    let told = mirror.follow(&typing);
    if told.new {
        let digits =
            |kind: InputType| if typing.masked { InputType::TYPE_NUMBER_VARIATION_PASSWORD | kind } else { kind };
        let kind = if typing.masked {
            InputType::TYPE_TEXT_VARIATION_PASSWORD
        } else if typing.verbatim {
            // Some keyboards go on suggesting with only the flag.
            InputType::TYPE_TEXT_VARIATION_VISIBLE_PASSWORD | InputType::TYPE_TEXT_FLAG_NO_SUGGESTIONS
        } else {
            InputType::TYPE_TEXT_FLAG_CAP_SENTENCES | InputType::TYPE_TEXT_FLAG_AUTO_CORRECT
        };
        // Enter is never heard of from a field of one line, so all of them have several.
        let words = InputType::TYPE_CLASS_TEXT | InputType::TYPE_TEXT_FLAG_MULTI_LINE | kind;
        let kind = match typing.keyboard {
            Keyboard::Words => words,
            Keyboard::Number => digits(InputType::TYPE_CLASS_NUMBER),
            Keyboard::Decimal => digits(InputType::TYPE_CLASS_NUMBER | InputType::TYPE_NUMBER_FLAG_DECIMAL),
            Keyboard::Phone => InputType::TYPE_CLASS_PHONE,
            Keyboard::Email => words | InputType::TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
            Keyboard::Web => words | InputType::TYPE_TEXT_VARIATION_URI,
        };
        activity.set_ime_editor_info(kind, TextInputAction::None, ImeOptions::IME_FLAG_NO_FULLSCREEN);
    }
    if let Some(held) = told.held {
        hold(&activity, held);
    }
    if told.new {
        activity.show_soft_input(false);
    }
}

/// A press in the field brings the keyboard back after it was put away.
pub fn show_keyboard() {
    if let Some(activity) = activity().filter(|_| lock(&MIRROR).following.is_some()) {
        activity.show_soft_input(false);
    }
}

pub fn typed() -> Option<(Typed, bool)> {
    let mirror = &mut *lock(&MIRROR);
    mirror.following?;
    let state = activity()?.text_input_state();
    let (start, end) = (state.selection.start as u32, state.selection.end as u32);
    mirror.typed(Held { text: state.text, selected: [start.min(end), start.max(end)] })
}

/// Whether there's anything to do it, which there isn't without `Guipui.kt`.
pub fn call(call: u64, name: &str, given: &Data) -> bool {
    let begun = ask_kotlin("call Kotlin", |env, class| {
        let (name, given) = (env.new_string(name)?, env.byte_array_from_slice(&given.0)?);
        let given = [(call as i64).into(), (&name).into(), (&given).into()];
        env.call_static_method(class, jni_str!("call"), jni_sig!("(JLjava/lang/String;[B)V"), &given)?.v()
    });
    begun.is_some()
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_guipui_Guipui_answered(
    mut env: EnvUnowned,
    _class: JClass,
    call: jlong,
    state: jint,
    data: JByteArray,
) {
    let heard = env.with_env(|env| -> Result<(), jni::errors::Error> {
        let data = Data(env.convert_byte_array(&data)?);
        let answer = match state {
            0 => Ok(data),
            1 => Err(NativeError::Failed(data.text().into_owned())),
            _ => Err(NativeError::Missing),
        };
        answered(call as u64, answer);
        Ok(())
    });
    heard.resolve::<LogErrorAndDefault>();
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_guipui_Guipui_told(mut env: EnvUnowned, _class: JClass, name: JString, data: JByteArray) {
    let heard = env.with_env(|env| -> Result<(), jni::errors::Error> {
        let data = Data(env.convert_byte_array(&data)?);
        told(&name.try_to_string(env)?, data);
        Ok(())
    });
    heard.resolve::<LogErrorAndDefault>();
}

/// A controller as it is now, or without a name as it goes. Says whether anybody listens.
#[cfg(feature = "controllers")]
#[unsafe(no_mangle)]
extern "system" fn Java_com_guipui_Guipui_padTold(
    mut env: EnvUnowned,
    _class: JClass,
    id: jint,
    name: JString,
    buttons: jint,
    leans: JFloatArray,
) -> jboolean {
    let heard = env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let id = id as usize;
        let name = name.try_to_string(env)?;
        if name.is_empty() {
            return Ok(tell_pad(Told::Gone(id)));
        }
        let mut leant = [0.0; 6];
        leans.get_region(env, 0, &mut leant)?;
        let [left_across, left_down, right_across, right_down, left_trigger, right_trigger] = leant;
        Ok(tell_pad(Told::Here(Pad {
            id,
            name,
            buttons: BUTTONS
                .into_iter()
                .enumerate()
                .filter(|(at, _)| buttons >> at & 1 == 1)
                .map(|(_, own)| own)
                .collect(),
            left: Point::new(left_across, left_down),
            right: Point::new(right_across, right_down),
            left_trigger,
            right_trigger,
        })))
    });
    heard.resolve::<LogErrorAndDefault>()
}

#[cfg(not(feature = "controllers"))]
#[unsafe(no_mangle)]
extern "system" fn Java_com_guipui_Guipui_padTold(
    _env: EnvUnowned,
    _class: JClass,
    _id: jint,
    _name: JString,
    _buttons: jint,
    _leans: JFloatArray,
) -> jboolean {
    false
}

/// Asks something of `Guipui` in `Guipui.kt`.
fn ask_kotlin<Answer>(
    what: &str,
    question: impl FnOnce(&mut Env, &JClass) -> Result<Answer, jni::errors::Error>,
) -> Option<Answer> {
    ask_activity(what, |env, activity| {
        // The system's own loader, which a thread of ours has, knows nothing of the application's classes.
        let class = LoaderContext::FromObject(activity).load_class(env, jni_str!("com.guipui.Guipui"), true)?;
        question(env, &class)
    })
}

/// The folder that's the application's own.
pub fn kept_in() -> Option<PathBuf> {
    activity()?.internal_data_path()
}

/// Which guipui `Guipui.kt` is from.
pub fn made_for() -> Option<String> {
    ask_kotlin("say which guipui it's from", |env, class| {
        let version = env.call_static_method(class, jni_str!("version"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        words(env, &version)
    })
    .flatten()
}

pub fn has_views() -> bool {
    let has = ask_kotlin("say whether it has views", |env, class| {
        env.call_static_method(class, jni_str!("hasViews"), jni_sig!("()Z"), &[])?.z()
    });
    has == Some(true)
}

pub fn tell(what: Tell, view: u32, name: &str, data: &Data) {
    ask_kotlin("tell a view", |env, class| {
        let (name, data) = (env.new_string(name)?, env.byte_array_from_slice(&data.0)?);
        let given = [(what as i32).into(), (view as i32).into(), (&name).into(), (&data).into()];
        env.call_static_method(class, jni_str!("viewTold"), jni_sig!("(IILjava/lang/String;[B)V"), &given)?.v()
    });
}

pub fn place(places: &[f32]) {
    ask_kotlin("place its views", |env, class| {
        let given = env.new_float_array(places.len())?;
        given.set_region(env, 0, places)?;
        env.call_static_method(class, jni_str!("place"), jni_sig!("([F)V"), &[(&given).into()])?.v()
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_guipui_Guipui_viewSays(
    mut env: EnvUnowned,
    _class: JClass,
    view: jint,
    what: jint,
    name: JString,
    data: JByteArray,
) {
    let heard = env.with_env(|env| -> Result<(), jni::errors::Error> {
        let data = Data(env.convert_byte_array(&data)?);
        views::said(view as u32, what as u8, &name.try_to_string(env)?, data);
        Ok(())
    });
    heard.resolve::<LogErrorAndDefault>();
}

/// Starts the application, which Android does by calling `android_main`.
///
/// ```ignore
/// guipui_window::phone_main!(your_crate::run);
/// ```
#[macro_export]
macro_rules! phone_main {
    ($run:path) => {
        #[unsafe(no_mangle)]
        fn android_main(activity: $crate::phone::android::Activity) {
            $crate::phone::android::began(activity);
            $crate::phone::run($run);
        }
    };
}
