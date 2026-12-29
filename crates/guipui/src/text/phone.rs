//! The fonts a phone has of its own, and which of them writes what the interface's own font can't.

use cosmic_text::{Fallback, PlatformFallback};
use unicode_script::Script;

#[cfg(target_os = "ios")]
use crate::text::apple;

#[cfg(target_os = "ios")]
pub const FONTS: &str = "/System/Library/Fonts";
#[cfg(target_os = "android")]
pub const FONTS: &str = "/system/fonts";

#[cfg(target_os = "ios")]
const COMMON: &[&str] = &["Helvetica Neue", "Apple Color Emoji", "Apple Symbols", "Menlo"];
#[cfg(target_os = "android")]
const COMMON: &[&str] = &["Roboto", "SamsungColorEmoji", "Noto Color Emoji", "Noto Sans Symbols", "Noto Sans CJK SC"];

/// Has a box for every letter there is, so whatever comes after it would never be tried.
const BOXES: &[&str] = &[".LastResort"];

#[derive(Debug)]
pub struct Phone;

impl Fallback for Phone {
    fn common_fallback(&self) -> &'static [&'static str] {
        COMMON
    }

    fn forbidden_fallback(&self) -> &'static [&'static str] {
        BOXES
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &'static [&'static str] {
        let found = families(script);
        if found.is_empty() { PlatformFallback.script_fallback(script, locale) } else { found }
    }
}

#[cfg(target_os = "ios")]
fn families(script: Script) -> &'static [&'static str] {
    match script {
        Script::Arabic => &["Geeza Pro"],
        Script::Armenian => &["Noto Sans Armenian"],
        Script::Bengali => &["Kohinoor Bangla"],
        Script::Devanagari => &["Kohinoor Devanagari"],
        Script::Ethiopic => &["Kefa III"],
        Script::Gujarati => &["Kohinoor Gujarati"],
        Script::Gurmukhi => &["Mukta Mahee"],
        Script::Han | Script::Bopomofo => apple::for_han(),
        Script::Hiragana | Script::Katakana => &["Hiragino Sans"],
        Script::Hangul => &["Apple SD Gothic Neo"],
        Script::Hebrew => &["Arial Hebrew"],
        Script::Kannada => &["Noto Sans Kannada"],
        Script::Khmer => &["Khmer Sangam MN"],
        Script::Lao => &["Lao Sangam MN"],
        Script::Malayalam => &["Malayalam Sangam MN"],
        Script::Myanmar => &["Myanmar Sangam MN"],
        Script::Oriya => &["Noto Sans Oriya"],
        Script::Sinhala => &["Sinhala Sangam MN"],
        Script::Tamil => &["Tamil Sangam MN"],
        Script::Telugu => &["Kohinoor Telugu"],
        Script::Thai => &["Thonburi"],
        _ => &[],
    }
}

#[cfg(target_os = "android")]
fn families(script: Script) -> &'static [&'static str] {
    match script {
        Script::Arabic => &["Noto Naskh Arabic"],
        Script::Armenian => &["Noto Sans Armenian"],
        Script::Bengali => &["Noto Sans Bengali"],
        Script::Devanagari => &["Noto Sans Devanagari"],
        Script::Ethiopic => &["Noto Sans Ethiopic"],
        Script::Georgian => &["Noto Sans Georgian"],
        Script::Gujarati => &["Noto Sans Gujarati"],
        Script::Gurmukhi => &["Noto Sans Gurmukhi"],
        Script::Han | Script::Bopomofo => &["Noto Sans CJK SC"],
        Script::Hiragana | Script::Katakana => &["Noto Sans CJK JP"],
        Script::Hangul => &["Noto Sans CJK KR"],
        Script::Hebrew => &["Noto Sans Hebrew"],
        Script::Kannada => &["Noto Sans Kannada"],
        Script::Khmer => &["Noto Sans Khmer"],
        Script::Lao => &["Noto Sans Lao"],
        Script::Malayalam => &["Noto Sans Malayalam"],
        Script::Myanmar => &["Noto Sans Myanmar"],
        Script::Oriya => &["Noto Sans Oriya"],
        Script::Sinhala => &["Noto Sans Sinhala"],
        Script::Tamil => &["Noto Sans Tamil"],
        Script::Telugu => &["Noto Sans Telugu"],
        Script::Thai => &["Noto Sans Thai"],
        _ => &[],
    }
}
