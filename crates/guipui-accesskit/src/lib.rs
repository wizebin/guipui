//! Hands a guipui interface to screen readers through AccessKit, and does what they ask of it.

#![allow(clippy::duplicate_mod, reason = "the two are the same but for the version of AccessKit they speak")]

#[cfg(feature = "bevy")]
pub mod bevy;
#[cfg(feature = "window")]
pub mod window;
