//! What `Guipui.swift` calls, and is called by.

use std::ffi::c_char;
use std::sync::OnceLock;

use dispatch2::DispatchQueue;
use guipui::geometry::Point;
use guipui::native::Data;
use winit::event::TouchPhase;

use crate::Wake;
use crate::native::{NativeError, answered, told};
use crate::phone::views::{self, Tell};

type Hearer = extern "C" fn(call: u64, name: *const u8, name_length: usize, data: *const u8, length: usize);

type ViewHearer =
    extern "C" fn(what: u8, view: u32, name: *const u8, name_length: usize, data: *const u8, length: usize);
type Placer = extern "C" fn(places: *const f32, count: usize);

static MADE_FOR: OnceLock<String> = OnceLock::new();
static HEARER: OnceLock<Hearer> = OnceLock::new();
static VIEWS: OnceLock<(ViewHearer, Placer)> = OnceLock::new();

/// # Safety
/// `bytes` has to be the beginning of `length` of them, or null.
unsafe fn copied(bytes: *const u8, length: usize) -> Vec<u8> {
    if bytes.is_null() {
        return Vec::new();
    }
    // SAFETY: as this function's own.
    unsafe { std::slice::from_raw_parts(bytes, length) }.to_vec()
}

/// Which guipui `Guipui.swift` is from.
///
/// # Safety
/// `version` has to end with a zero.
#[unsafe(no_mangle)]
unsafe extern "C" fn guipui_made_for(version: *const c_char) {
    // SAFETY: as this function's own.
    let version = unsafe { std::ffi::CStr::from_ptr(version) };
    let _ = MADE_FOR.set(version.to_string_lossy().into_owned());
}

/// `None` for an application that has no `Guipui.swift`.
pub fn made_for() -> Option<String> {
    MADE_FOR.get().cloned()
}

/// What does the calls, on the main thread. Before the application starts.
#[unsafe(no_mangle)]
extern "C" fn guipui_hear_calls(hearer: Hearer) {
    let _ = HEARER.set(hearer);
}

/// `state` is 0 for an answer, 1 for words about why there's none, and 2 where nothing does it.
///
/// # Safety
/// `bytes` has to be the beginning of `length` of them, or null.
#[unsafe(no_mangle)]
unsafe extern "C" fn guipui_answer(call: u64, state: u8, bytes: *const u8, length: usize) {
    // SAFETY: as this function's own.
    let data = Data(unsafe { copied(bytes, length) });
    let answer = match state {
        0 => Ok(data),
        1 => Err(NativeError::Failed(data.text().into_owned())),
        _ => Err(NativeError::Missing),
    };
    answered(call, answer);
}

/// # Safety
/// `name` has to end with a zero, and `bytes` be the beginning of `length` of them, or null.
#[unsafe(no_mangle)]
unsafe extern "C" fn guipui_tell(name: *const c_char, bytes: *const u8, length: usize) {
    // SAFETY: as this function's own.
    let (name, data) = unsafe { (std::ffi::CStr::from_ptr(name), copied(bytes, length)) };
    told(&name.to_string_lossy(), Data(data));
}

/// Whether there's anything to do it.
pub fn call(call: u64, name: &str, given: &Data) -> bool {
    let Some(hearer) = HEARER.get().copied() else { return false };
    let (name, given) = (name.to_owned(), given.clone());
    DispatchQueue::main().exec_async(move || hearer(call, name.as_ptr(), name.len(), given.0.as_ptr(), given.0.len()));
    true
}

/// What makes and places views, on the main thread. Before the application starts, and only if it has any.
#[unsafe(no_mangle)]
extern "C" fn guipui_hear_views(hearer: ViewHearer, placer: Placer) {
    let _ = VIEWS.set((hearer, placer));
}

/// # Safety
/// `name` and `data` have to be the beginning of as many bytes as is said, or null.
#[unsafe(no_mangle)]
unsafe extern "C" fn guipui_view_says(
    view: u32,
    what: u8,
    name: *const u8,
    name_length: usize,
    data: *const u8,
    length: usize,
) {
    // SAFETY: as this function's own.
    let (name, data) = unsafe { (copied(name, name_length), copied(data, length)) };
    views::said(view, what, &String::from_utf8_lossy(&name), Data(data));
}

/// A finger that began on a view and is the interface's after all, in points. `phase` is 0 as it begins, 1 as it moves, 2 as
/// it's lifted and 3 if it's taken away.
#[unsafe(no_mangle)]
extern "C" fn guipui_touch(phase: u8, x: f32, y: f32) {
    let phase = match phase {
        0 => TouchPhase::Started,
        1 => TouchPhase::Moved,
        2 => TouchPhase::Ended,
        _ => TouchPhase::Cancelled,
    };
    views::wake(Wake::Finger(phase, Point::new(x, y)));
}

pub fn has_views() -> bool {
    VIEWS.get().is_some()
}

pub fn tell(what: Tell, view: u32, name: &str, data: &Data) {
    if let Some((hearer, _)) = VIEWS.get() {
        hearer(what as u8, view, name.as_ptr(), name.len(), data.0.as_ptr(), data.0.len());
    }
}

pub fn place(places: &[f32]) {
    if let Some((_, placer)) = VIEWS.get() {
        placer(places.as_ptr(), places.len());
    }
}
