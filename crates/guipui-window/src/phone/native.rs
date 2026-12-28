//! What `Guipui.swift` calls, and is called by.

use std::ffi::c_char;
use std::sync::OnceLock;

use dispatch2::DispatchQueue;

use crate::native::{Data, NativeError, answered, told};

type Hearer = extern "C" fn(call: u64, name: *const u8, name_length: usize, data: *const u8, length: usize);

static HEARER: OnceLock<Hearer> = OnceLock::new();

/// # Safety
/// `bytes` has to be the beginning of `length` of them, or null.
unsafe fn copied(bytes: *const u8, length: usize) -> Vec<u8> {
    if bytes.is_null() {
        return Vec::new();
    }
    // SAFETY: as this function's own.
    unsafe { std::slice::from_raw_parts(bytes, length) }.to_vec()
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
