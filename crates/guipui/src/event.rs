use crate::file::File;
use crate::geometry::{Axis, Point, Size};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub phase: PointerPhase,
    pub pointer: PointerId,
    pub kind: PointerKind,
    pub button: PointerButton,
    /// How many presses this makes in quick succession at one place: 2 in a double click.
    pub clicks: u32,
    /// From 0 to 1, and always 1 from something that can't tell.
    pub pressure: f32,
    pub position: Point,
    pub local: Point,
    pub size: Size,
    pub modifiers: Modifiers,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollEvent {
    pub delta: Point,
    pub local: Point,
    pub size: Size,
    pub modifiers: Modifiers,
}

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
    FilesOver {
        position: Option<Point>,
    },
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
            Event::Scroll { position, delta: by } | Event::Fling { position, velocity: by } => {
                whole(position) && whole(by)
            }
            Event::FilesOver { position } | Event::FilesDropped { position, .. } => position.as_ref().is_none_or(whole),
            Event::Pressure { pressure, .. } => pressure.is_finite(),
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
            Event::Scroll { .. } => "scroll",
            Event::Fling { .. } => "fling",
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
