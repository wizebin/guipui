//! Calling the Swift and the Kotlin that an application has beside its Rust, and being told things by them.

use std::collections::HashMap;
use std::fmt::{Display, Formatter, Result as Written};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use guipui::native::Data;

use crate::app::Handle;
#[cfg(target_os = "macos")]
use crate::mac_view::ask;
#[cfg(target_os = "android")]
use crate::phone::android::call as ask;
#[cfg(target_os = "ios")]
use crate::phone::native::call as ask;
#[cfg(feature = "testing")]
use crate::{Asked, Waker, Wakes};

/// Most each name keeps of what it's told before anything hears it.
const KEPT: usize = 100;
/// Goes before the key of a view and before the name of what's asked of it. `Guipui.swift` and `Guipui.kt` know it too.
pub(crate) const APART: char = '\u{1f}';

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NativeError {
    /// Nothing there does it, as on a desk.
    Missing,
    /// What the Swift or the Kotlin, or a Mac's view, gave to `fail`.
    Failed(String),
}

impl Display for NativeError {
    fn fmt(&self, out: &mut Formatter) -> Written {
        match self {
            NativeError::Missing => out.write_str("it can't be done here"),
            NativeError::Failed(why) => out.write_str(why),
        }
    }
}

impl std::error::Error for NativeError {}

pub type Answer = Result<Data, NativeError>;

type Done = Box<dyn FnOnce(Answer) + Send>;
pub(crate) type Hears = Box<dyn Fn(Data) + Send>;

/// A call in a test, which `Bench::answer` answers.
#[cfg(feature = "testing")]
pub struct Called {
    /// The key of the `native` element it's for, from `Handle::call_view`.
    pub view: Option<String>,
    pub name: String,
    pub given: Data,
    pub(crate) done: Done,
}

enum Told {
    Waiting(Vec<Data>),
    Heard(Hears),
}

static CALLS: LazyLock<Mutex<HashMap<u64, Done>>> = LazyLock::new(Mutex::default);
static TOLD: LazyLock<Mutex<HashMap<String, Told>>> = LazyLock::new(Mutex::default);

fn lock<Value>(shared: &'static Mutex<Value>) -> MutexGuard<'static, Value> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The second answer to a call is let go.
#[cfg_attr(not(any(target_os = "macos", target_os = "ios", target_os = "android")), allow(dead_code))]
pub(crate) fn answered(call: u64, answer: Answer) {
    let done = lock(&CALLS).remove(&call);
    if let Some(done) = done {
        done(answer);
    }
}

pub(crate) fn told(name: &str, data: Data) {
    let mut told = lock(&TOLD);
    match told.entry(name.to_owned()).or_insert_with(|| Told::Waiting(Vec::new())) {
        Told::Heard(hears) => hears(data),
        Told::Waiting(waiting) if waiting.len() < KEPT => waiting.push(data),
        Told::Waiting(_) => log::warn!("nothing hears {name:?}, so it's no longer kept"),
    }
}

fn begin(name: &str, given: &Data, done: Done) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let call = LAST.fetch_add(1, Ordering::Relaxed);
    lock(&CALLS).insert(call, done);
    if !ask(call, name, given) {
        answered(call, Err(NativeError::Missing));
    }
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
fn ask(_call: u64, _name: &str, _given: &Data) -> bool {
    false
}

impl<M: Send + 'static> Handle<M> {
    /// Has the application's own Swift or Kotlin do something, which is whatever was given to `Guipui.on` with this name.
    /// The answer comes later as a message, and on a desk it's `NativeError::Missing`.
    ///
    /// ```ignore
    /// self.handle.call("share", "What to share", |answer| Message::Shared(answer.is_ok()));
    /// ```
    pub fn call(&self, name: &str, given: impl Into<Data>, answered: impl FnOnce(Answer) -> M + Send + 'static) {
        self.ask(name, given.into(), answered);
    }

    /// As `call`, for the view of the `native` element that has this key, which has its own `on(name)` for it, or on a Mac its `MacView::asked`. The answer is
    /// `NativeError::Missing` while there's no such view.
    ///
    /// ```ignore
    /// self.handle.call_view("page", "reload", "", |answer| Message::Reloaded(answer.is_ok()));
    /// ```
    pub fn call_view(
        &self,
        view: &str,
        name: &str,
        given: impl Into<Data>,
        answered: impl FnOnce(Answer) -> M + Send + 'static,
    ) {
        self.ask(&format!("{APART}{view}{APART}{name}"), given.into(), answered);
    }

    fn ask(&self, name: &str, given: Data, answered: impl FnOnce(Answer) -> M + Send + 'static) {
        let handle = self.clone();
        let done: Done = Box::new(move |answer| handle.send(answered(answer)));
        #[cfg(feature = "testing")]
        if let Some(Waker(Wakes::Bench(asked))) = self.waker() {
            let (view, name) = match name.strip_prefix(APART).and_then(|both| both.split_once(APART)) {
                Some((view, name)) => (Some(view.to_owned()), name.to_owned()),
                None => (None, name.to_owned()),
            };
            asked.send(Asked::Call(Called { view, name, given, done })).ok();
            return;
        }
        begin(name, &given, done);
    }

    /// Makes a message of what `Guipui.tell` says with this name, and of what it said before anything heard it. Only the last
    /// to hear a name is told.
    pub fn on_told(&self, name: &str, heard: impl Fn(Data) -> M + Send + 'static) {
        let handle = self.clone();
        let hears: Hears = Box::new(move |data| handle.send(heard(data)));
        #[cfg(feature = "testing")]
        if let Some(Waker(Wakes::Bench(asked))) = self.waker() {
            asked.send(Asked::Hears(name.to_owned(), hears)).ok();
            return;
        }
        let before = lock(&TOLD).insert(name.to_owned(), Told::Heard(hears));
        if let Some(Told::Waiting(waiting)) = before {
            waiting.into_iter().for_each(|data| told(name, data));
        }
    }
}

#[cfg(test)]
mod tests {
    use guipui::native::Data;

    use super::{NativeError, told};
    use crate::app::Handle;

    #[test]
    fn a_call_on_a_desk_is_answered_that_nothing_does_it() {
        let (handle, sent) = Handle::apart();
        handle.call("share", "words", |answer| answer);
        assert_eq!(sent.try_recv(), Ok(Err(NativeError::Missing)));
    }

    #[test]
    fn what_was_told_before_anything_heard_is_told_then() {
        let (handle, sent) = Handle::apart();
        told("battery", "80".into());
        told("battery", "79".into());
        handle.on_told("battery", |level| level.text().into_owned());
        told("battery", Data::from("78"));
        told("something else", Data::default());
        assert_eq!(sent.try_iter().collect::<Vec<_>>(), ["80", "79", "78"]);
    }

    #[test]
    fn a_secret_isnt_written_in_a_log() {
        assert_eq!(format!("{:?}", Data::from("secret")), "Data(6 bytes)");
    }
}
