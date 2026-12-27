//! Hands a guipui interface to screen readers through AccessKit, and does what they ask of it.
//!
//! The two modules are the same but for the version of AccessKit they speak.

#![allow(clippy::duplicate_mod)]

#[cfg(feature = "bevy")]
pub mod bevy;
#[cfg(feature = "window")]
pub mod window;
