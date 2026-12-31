//! Views of the system's own, such as a web page or a map, given room among elements with [`native`](crate::element::native).

use std::borrow::Cow;
use std::fmt::{Debug, Formatter, Result as Written};
use std::sync::Arc;

use crate::geometry::{Point, Rect, Size};
use crate::id::NodeId;

/// What goes either way between Rust and Swift or Kotlin: words, or anything else as bytes.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Data(pub Vec<u8>);

impl Data {
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.0)
    }
}

/// It may be a secret, so it doesn't say what's in it.
impl Debug for Data {
    fn fmt(&self, out: &mut Formatter) -> Written {
        write!(out, "Data({} bytes)", self.0.len())
    }
}

impl From<&str> for Data {
    fn from(text: &str) -> Data {
        Data(text.into())
    }
}

impl From<String> for Data {
    fn from(text: String) -> Data {
        Data(text.into())
    }
}

impl From<&String> for Data {
    fn from(text: &String) -> Data {
        Data(text.as_str().into())
    }
}

impl From<Vec<u8>> for Data {
    fn from(bytes: Vec<u8>) -> Data {
        Data(bytes)
    }
}

impl From<&[u8]> for Data {
    fn from(bytes: &[u8]) -> Data {
        Data(bytes.into())
    }
}

/// Which view an element is for, and what it's given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Native {
    pub name: Arc<str>,
    pub given: Data,
}

/// Which `native` elements a host has views for. What's in any other is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Natives {
    #[default]
    None,
    All,
    /// Those with these names, which Tab goes into.
    Named(Arc<[Arc<str>]>),
}

impl From<bool> for Natives {
    fn from(all: bool) -> Natives {
        if all { Natives::All } else { Natives::None }
    }
}

impl Natives {
    pub(crate) fn have(&self, native: &Option<Arc<Native>>) -> bool {
        let Some(native) = native else { return false };
        match self {
            Natives::None => false,
            Natives::All => true,
            Natives::Named(names) => names.contains(&native.name),
        }
    }

    pub(crate) fn enters(&self, native: &Option<Arc<Native>>) -> bool {
        matches!(self, Natives::Named(_)) && self.have(native)
    }
}

/// The one of `views` that a press at this point is for, if it's for one.
pub fn native_at<'views>(
    views: impl DoubleEndedIterator<Item = &'views NativeView>,
    point: Point,
) -> Option<&'views NativeView> {
    let found = views.rev().find(|view| view.seen.contains(point))?;
    let covered = found.covers.iter().any(|cover| cover.contains(point));
    Some(found).filter(|view| view.reachable && !view.ways.gliding && !covered)
}

/// The ways a finger could move over it for something around it to scroll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ways {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// Something around it is gliding, and a finger put down is to stop that and not for the view.
    pub gliding: bool,
}

/// Where one is now, for a host to put it, from [`Ui::native_views`](crate::ui::Ui::native_views).
#[derive(Clone, Debug, PartialEq)]
pub struct NativeView {
    pub id: NodeId,
    pub key: Option<String>,
    pub label: Option<String>,
    pub native: Arc<Native>,
    /// As it's shown, in the window.
    pub rect: Rect,
    /// Its own, in whole pixels, which only laying it out again changes. `rect` can be a little off that as it moves, and a
    /// view that's made another size for that would draw itself anew each time.
    pub size: Size,
    /// How much larger than its own size it's shown.
    pub scale: f32,
    /// The part of it that nothing it's in cuts off, and empty when it's scrolled out of sight.
    pub seen: Rect,
    /// What's over it and has the pointer there in its place.
    pub covers: Vec<Rect>,
    pub ways: Ways,
    /// False behind something that has to be answered first.
    pub reachable: bool,
}
