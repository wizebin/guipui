//! A UI library with no engine attached: elements in; layout, messages and paint out.
//!
//! ```
//! use guipui::element::{Element, column, text};
//!
//! #[derive(Clone)]
//! struct Pressed;
//!
//! fn view(presses: u32) -> Element<Pressed> {
//!     column().pad(24).gap(12).child(format!("Pressed {presses} times")).child(text("Press me").on_press(Pressed))
//! }
//! # view(3);
//! ```
//!
//! # Install it
//!
//! It isn't on crates.io yet, so cargo gets it from GitHub. It needs Rust 1.92 or later, and on Linux the libudev headers.
//!
//! ```sh
// Clippy asks for what is already so there.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]
#![doc = concat!(
    "cargo add --git https://github.com/wizebin/guipui --tag v",
    env!("CARGO_PKG_VERSION"),
    " guipui guipui-macros guipui-widgets guipui-window"
)]
//! ```
//!
//! # Where to look
//!
//! | Look in | For |
//! | --- | --- |
//! | [`element`] | What an interface is made of, and everything that can be asked of an element |
//! | [`component`] | Parts that remember something of their own: `component`, `Cx`, `State` |
//! | [`ui`] | [`ui::Ui`], the running interface that a window or a test drives |
//! | [`style`], [`geometry`] | `Length`, `Align`, `Justify`, `Float`; points, sizes and rectangles |
//! | [`paint`] | Colours, borders, transforms, shaders and canvases |
//! | [`event`], [`keymap`], [`command`] | Keys, pointers and shortcuts |
//! | [`history`] | Undo and redo for a document |
//!
//! `guipui-window` opens a window with one in it, and `guipui-widgets` has ready-made controls. The guide in the repository
//! goes through a whole application.

pub mod access;
pub mod animation;
pub mod command;
pub mod component;
pub mod element;
pub mod event;
pub mod file;
pub mod geometry;
pub mod group;
pub mod history;
pub mod id;
pub mod keymap;
pub mod menu;
pub mod native;
pub mod paint;
pub mod platform;
pub mod profile;
pub mod style;
pub mod text;
pub mod tracks;
pub mod ui;

/// The version of guipui something was built with, which is also its tag on GitHub after a `v`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
