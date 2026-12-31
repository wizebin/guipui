//! What a host tells the interface of, and what handlers are given.

use std::sync::Arc;

use crate::file::File;
use crate::geometry::{Axis, Point, Size};

/// Which finger, pen or mouse. The usual one is the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PointerId(pub u64);

impl PointerId {
    pub const MOUSE: PointerId = PointerId(0);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    Mouse,
    Touch,
    Pen,
}

impl PointerKind {
    /// Whether it can be over something without pressing it, and says exactly where it is.
    pub fn is_precise(self) -> bool {
        self != PointerKind::Touch
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PointerButton {
    #[default]
    Main,
    Secondary,
    Middle,
    Back,
    Forward,
    Other(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    pub fn axis(self) -> Axis {
        match self {
            Direction::Up | Direction::Down => Axis::Vertical,
            Direction::Left | Direction::Right => Axis::Horizontal,
        }
    }

    pub fn forward(self) -> bool {
        matches!(self, Direction::Down | Direction::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Key {
    Backspace,
    Delete,
    Enter,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Space,
    Character(char),
    Function(u8),
    Custom(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { shift: false, control: false, alt: false, meta: false };
}

/// A key and what's held with it. Printed, it's as the system writes it: `⇧⌘C` on a Mac, and `Ctrl+Shift+C` elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub key: Key,
    pub modifiers: Modifiers,
}

impl Shortcut {
    pub const fn new(key: Key) -> Shortcut {
        Shortcut { key, modifiers: Modifiers::NONE }
    }

    pub const fn shift(mut self) -> Shortcut {
        self.modifiers.shift = true;
        self
    }

    pub const fn control(mut self) -> Shortcut {
        self.modifiers.control = true;
        self
    }

    pub const fn alt(mut self) -> Shortcut {
        self.modifiers.alt = true;
        self
    }

    pub const fn meta(mut self) -> Shortcut {
        self.modifiers.meta = true;
        self
    }
}

impl From<Key> for Shortcut {
    fn from(key: Key) -> Shortcut {
        Shortcut::new(key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
}

/// A key as it goes down, once however long it's held, or as it comes up. Letters are in lower case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyChange {
    pub key: Key,
    pub down: bool,
}

/// What `on_pointer` and `on_button` hear, from a press on an element until it's let go of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub phase: PointerPhase,
    /// With `Up`, whether it was taken away rather than let go of, as by a call or a swipe from the screen's edge. A drag is over
    /// either way, but what letting go would have done is best left undone.
    pub cancelled: bool,
    pub pointer: PointerId,
    pub kind: PointerKind,
    pub button: PointerButton,
    /// How many presses this makes in quick succession at one place: 2 in a double click.
    pub clicks: u32,
    /// From 0 to 1, and always 1 from something that can't tell.
    pub pressure: f32,
    /// In the window.
    pub position: Point,
    /// From the element's own corner, before any `transform`. In a drag it goes on past the element's edges.
    pub local: Point,
    /// The element's.
    pub size: Size,
    /// The keys held with it.
    pub modifiers: Modifiers,
}

impl PointerEvent {
    /// The main button of a mouse, pressed once, on an element at the window's corner with no size. It's for a test to say
    /// what's different about its own: `PointerEvent { pressure: 0.4, ..PointerEvent::new(phase, position) }`.
    pub fn new(phase: PointerPhase, position: Point) -> PointerEvent {
        PointerEvent {
            phase,
            cancelled: false,
            pointer: PointerId::MOUSE,
            kind: PointerKind::Mouse,
            button: PointerButton::Main,
            clicks: 1,
            pressure: 1.0,
            position,
            local: position,
            size: Size::default(),
            modifiers: Modifiers::NONE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeWay {
    Left,
    Right,
    Up,
    Down,
    Sideways,
    UpOrDown,
}

/// The main button pressed on a cell of a grid, or a row of a list, and dragged on over others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellEvent {
    /// `Move` only comes as it gets to another cell.
    pub phase: PointerPhase,
    /// As in a `PointerEvent`.
    pub cancelled: bool,
    pub row: usize,
    /// Always 0 in a list.
    pub column: usize,
    /// Whether the pointer is on the cell itself. Otherwise it's the nearest, as under the last row or beside the last column.
    pub inside: bool,
    pub clicks: u32,
    pub modifiers: Modifiers,
}

fn share(position: Point, size: Size, axis: Axis) -> f32 {
    (axis.of(position) / axis.main(size).max(1.0)).clamp(0.0, 1.0)
}

/// Something being dragged inside the window, over an element that takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemOver {
    /// As it was given to `drag_item`.
    pub item: Arc<str>,
    /// From the corner of what it's over.
    pub position: Point,
    /// Of what it's over.
    pub size: Size,
}

impl ItemOver {
    /// How far along what it's over it is, from 0 to 1. Less than a half is nearer to what's before it.
    pub fn along(&self, axis: Axis) -> f32 {
        share(self.position, self.size, axis)
    }
}

/// Where files from another application are, over an element that hears of them.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct FilesOver {
    /// From the corner of what they're over. X11 doesn't say.
    pub position: Option<Point>,
    /// Of what they're over.
    pub size: Size,
}

impl FilesOver {
    /// How far along what they're over they are, from 0 to 1, as in `ItemOver`.
    pub fn along(&self, axis: Axis) -> Option<f32> {
        self.position.map(|position| share(position, self.size, axis))
    }
}

/// Where something that was dragged was let go of.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ItemEnd {
    /// In the window, or outside of it if it was let go of there.
    pub position: Point,
    /// Whether an element took it.
    pub taken: bool,
}

/// Two fingers moving apart or together, on a screen or a trackpad, or a wheel turned with Control held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinch {
    /// How much bigger things should be than when this was last told of: 1 is no change.
    pub by: f32,
    /// What's between the fingers, which should stay there, from the corner of the element.
    pub position: Point,
    /// How far that has moved since.
    pub moved: Point,
    /// Of the element.
    pub size: Size,
}

impl SwipeWay {
    pub fn axis(self) -> Axis {
        match self {
            SwipeWay::Left | SwipeWay::Right | SwipeWay::Sideways => Axis::Horizontal,
            SwipeWay::Up | SwipeWay::Down | SwipeWay::UpOrDown => Axis::Vertical,
        }
    }

    pub(crate) fn takes(self, axis: Axis, moved: f32) -> bool {
        self.axis() == axis
            && match self {
                SwipeWay::Left | SwipeWay::Up => moved < 0.0,
                SwipeWay::Right | SwipeWay::Down => moved > 0.0,
                SwipeWay::Sideways | SwipeWay::UpOrDown => true,
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipePhase {
    Began,
    Moved,
    /// Let go of.
    Ended,
    /// Taken away, as when the system wants the finger for something else. Put things back.
    Cancelled,
}

/// A drag one way, as it goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swipe {
    pub phase: SwipePhase,
    pub way: SwipeWay,
    /// Since it was pressed, in logical pixels to the right or down. A finger can come back past where it began.
    pub moved: f32,
    /// In logical pixels a second, to the right or down.
    pub speed: f32,
    pub position: Point,
    /// Of what's hearing it.
    pub size: Size,
}

/// How long a thing let go of is taken to carry on.
const CARRIES_ON: f32 = 0.2;

impl Swipe {
    /// How far it would get if it weren't stopped, for deciding what a flick meant.
    pub fn heading(&self) -> f32 {
        self.moved + self.speed * CARRIES_ON
    }
}

/// What `on_scroll` hears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollEvent {
    /// How far to go, in logical pixels. Positive is right and down. A wheel turned with Shift held goes sideways.
    pub delta: Point,
    /// Where the pointer is, from the element's own corner.
    pub local: Point,
    /// The element's.
    pub size: Size,
    pub modifiers: Modifiers,
    /// Whether a wheel was turned by a notch, and not fingers on a trackpad. A browser doesn't say, so it's false there.
    pub notched: bool,
}

/// What a host tells the interface.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Event {
    PointerDown {
        pointer: PointerId,
        position: Point,
        kind: PointerKind,
    },
    PointerMove {
        pointer: PointerId,
        position: Point,
        kind: PointerKind,
    },
    PointerUp {
        pointer: PointerId,
        position: Point,
    },
    PointerCancel {
        pointer: PointerId,
    },
    /// Any button but the main one. The secondary one going down is told of as `Secondary` too, after this.
    Button {
        button: PointerButton,
        down: bool,
        position: Point,
        kind: PointerKind,
    },
    /// How hard a pointer presses in what's next heard of it, from 0 to 1.
    Pressure {
        pointer: PointerId,
        pressure: f32,
    },
    Secondary {
        position: Point,
    },
    Menu,
    PointerLeave,
    /// Positive `delta.y` scrolls down.
    Scroll {
        position: Point,
        delta: Point,
    },
    /// As `Scroll`, for a wheel that turns in notches.
    Notch {
        position: Point,
        delta: Point,
    },
    /// `by` is how much bigger things should be: 1 is no change.
    Pinch {
        position: Point,
        by: f32,
    },
    /// In pixels per second; positive `y` is down.
    Fling {
        position: Point,
        velocity: Point,
    },
    Nav(Direction),
    Activate,
    Back,
    Text(String),
    Key(Key),
    /// Told apart from what the key does, which comes as `Key` or `Text`.
    KeyChange(KeyChange),
    /// The window lost the focus, so whatever is let go of now won't be heard.
    LetGo,
    Compose(String),
    Modifiers(Modifiers),
    /// Files are being dragged over the window, at a place if the system says which.
    FilesOver {
        position: Option<Point>,
    },
    /// They were taken away again, without being dropped.
    FilesLeft,
    FilesDropped {
        position: Option<Point>,
        files: Vec<File>,
    },
}

impl Event {
    pub(crate) fn is_finite(&self) -> bool {
        let whole = |point: &Point| point.x.is_finite() && point.y.is_finite();
        match self {
            Event::PointerDown { position, .. }
            | Event::PointerMove { position, .. }
            | Event::PointerUp { position, .. }
            | Event::Button { position, .. }
            | Event::Secondary { position } => whole(position),
            Event::Scroll { position, delta: by }
            | Event::Notch { position, delta: by }
            | Event::Fling { position, velocity: by } => whole(position) && whole(by),
            Event::FilesOver { position } | Event::FilesDropped { position, .. } => position.as_ref().is_none_or(whole),
            Event::Pressure { pressure, .. } => pressure.is_finite(),
            Event::Pinch { position, by } => whole(position) && by.is_finite() && *by > 0.0,
            _ => true,
        }
    }

    pub(crate) fn name(&self) -> &'static str {
        match self {
            Event::PointerDown { .. } => "pointer down",
            Event::PointerMove { .. } => "pointer move",
            Event::PointerUp { .. } => "pointer up",
            Event::PointerCancel { .. } => "pointer cancel",
            Event::Button { .. } => "button",
            Event::Pressure { .. } => "pressure",
            Event::Secondary { .. } => "secondary press",
            Event::Menu => "menu",
            Event::PointerLeave => "pointer leave",
            Event::Scroll { .. } | Event::Notch { .. } => "scroll",
            Event::Fling { .. } => "fling",
            Event::Pinch { .. } => "pinch",
            Event::Nav(_) => "navigate",
            Event::Activate => "activate",
            Event::Back => "back",
            Event::Text(_) => "text",
            Event::Key(_) => "key",
            Event::KeyChange(_) => "key change",
            Event::LetGo => "let go",
            Event::Compose(_) => "compose",
            Event::Modifiers(_) => "modifiers",
            Event::FilesOver { .. } => "files over",
            Event::FilesLeft => "files left",
            Event::FilesDropped { .. } => "files dropped",
        }
    }
}

/// What came of an event.
#[derive(Debug, PartialEq)]
pub struct Response<M> {
    pub messages: Vec<M>,
    pub consumed: bool,
}

impl<M> Response<M> {
    pub fn ignored() -> Response<M> {
        Response { messages: Vec::new(), consumed: false }
    }

    pub fn consumed() -> Response<M> {
        Response { messages: Vec::new(), consumed: true }
    }

    pub fn merge(&mut self, other: Response<M>) {
        self.messages.extend(other.messages);
        self.consumed |= other.consumed;
    }
}

/// What a key does when nothing takes it as a key: the arrows steer the focus, Enter presses and Escape goes back.
pub fn steer(key: Key) -> Option<Event> {
    match key {
        Key::Up => Some(Event::Nav(Direction::Up)),
        Key::Down => Some(Event::Nav(Direction::Down)),
        Key::Left => Some(Event::Nav(Direction::Left)),
        Key::Right => Some(Event::Nav(Direction::Right)),
        Key::Enter => Some(Event::Activate),
        Key::Escape => Some(Event::Back),
        _ => None,
    }
}
