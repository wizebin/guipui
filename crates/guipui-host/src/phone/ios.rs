use std::path::PathBuf;

use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_ui_kit::UIPasteboard;

/// What Apple calls plain text.
const TEXT: &str = "public.utf8-plain-text";

pub fn read_text() -> Option<String> {
    // SAFETY: it only asks. The system may ask the user first.
    let text = unsafe { UIPasteboard::generalPasteboard().string() };
    text.map(|text| text.to_string())
}

pub fn write_text(text: &str) {
    // SAFETY: it copies the string.
    unsafe { UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(text))) };
}

pub fn read_files() -> Vec<PathBuf> {
    Vec::new()
}

pub fn read_kind(kind: &str) -> Option<Vec<u8>> {
    let held = UIPasteboard::generalPasteboard().dataForPasteboardType(&NSString::from_str(kind))?;
    Some(held.to_vec())
}

pub fn write_kinds(text: &str, kinds: &[(&str, &[u8])]) {
    let plain = (TEXT, text.as_bytes());
    let (names, held): (Vec<_>, Vec<_>) = std::iter::once(plain)
        .chain(kinds.iter().copied())
        .map(|(kind, bytes)| (NSString::from_str(kind), NSData::with_bytes(bytes).into_super().into_super()))
        .unzip();
    let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
    let item = NSDictionary::from_retained_objects(&names, &held);
    // SAFETY: each is data under the name of its kind, as it asks.
    unsafe { UIPasteboard::generalPasteboard().setItems(&NSArray::from_retained_slice(&[item])) };
}
