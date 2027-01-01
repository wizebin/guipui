//! The interface as it runs: give it a root and events, and draw what it says.

mod act;
mod cells;
#[cfg(any(debug_assertions, feature = "testing"))]
mod check;
mod code;
mod cursors;
pub mod desktop;
mod draw;
#[cfg(feature = "testing")]
pub mod driver;
pub mod edit;
mod entry;
mod focus;
mod group;
mod held;
mod inspect;
mod keys;
pub mod layout;
mod lift;
mod native;
mod nav;
mod pace;
mod pinch;
mod places;
mod pointer;
mod profile_panel;
#[cfg(feature = "testing")]
pub mod review;
mod scroll;
mod text_menu;
mod touch;
mod tree;
pub mod wishes;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use crate::component::{Action, Proxy, Screen, Task};
use crate::element::Element;
use crate::event::{Event, Key, Modifiers, PointerButton, PointerId, PointerKind, Response, Shortcut, SwipeWay};
use crate::file::File;
use crate::geometry::{Axis, Edge, Insets, Point, Rect, Size};
use crate::id::{IdMap, NodeId};
use crate::keymap::Keymap;
use crate::paint::Paint;
use crate::paint::bent::Way;
use crate::paint::display::{Hints, Scrollbars, effect_of, pose_of};
use crate::paint::panel::Mounts;
use crate::paint::projection::Projection;
use crate::paint::shader::Overlay;
use crate::platform::{NoPlatform, Platform, Preferences};
use crate::profile::{self, Phase};
use crate::text::menu::TextMenu;
use crate::text::rich::Selected;
use crate::text::{FixedMeasure, TextMeasure};
use crate::ui::cells::Celled;
use crate::ui::edit::{Edit, Marked};
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Layout, Node, ScrollInfo};
use crate::ui::lift::{Lifted, Returning};
use crate::ui::pace::Pace;
use crate::ui::pinch::Pinching;
use crate::ui::profile_panel::Panel;
use crate::ui::text_menu::Opened;
use crate::ui::tree::{Pass, Tree};
use crate::ui::wishes::Wish;

pub const DRAG_SLOP: f32 = 12.0;
/// A finger held still this long is pointing, whichever way it moves next.
pub const HOLD_SECONDS: f64 = 0.4;
const CLICK_SECONDS: f64 = 0.4;
/// A press still for this long may have lost its release.
pub const STALE_PRESS_SECONDS: f32 = 5.0;
/// What Apple's own scrolling slows down by.
pub const FRICTION: f32 = 2.0;
pub const STOP_SPEED: f32 = 10.0;
pub const FOCUS_MARGIN: f32 = 8.0;
/// Lists in lists may take a few frames to be as long as they are, and some never are.
const RESTLESS: usize = 32;
/// The least a clock takes that has a side of the screen to itself.
const CLOCK_COLUMN: f32 = 56.0;
/// Kept clear at the top where nothing is, for the screen's own corners are round.
const CORNER: f32 = 8.0;
pub const MOTION_MEMORY: f64 = 0.5;
pub const SCROLL_MEMORY: f64 = 600.0;
pub const SCROLL_STEP: f32 = 0.4;

/// How the interface behaves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// What the pointer is over has the focus, as in a game's menu.
    pub focus_follows_pointer: bool,
    /// An arrow at the end goes back to the beginning.
    pub nav_wraps: bool,
    /// Tab and Shift with Tab go to the next and the one before.
    pub tab_moves_focus: bool,
    /// Lets the arrow keys move the focus out of a text field once the caret can go no further, as a game might want.
    /// Otherwise only Up and Down do, and only from a field of one line. A controller always can.
    pub arrows_leave_text: bool,
    /// An arrow goes on from what's in view if what had the focus was scrolled away, and doesn't scroll back to it.
    pub nav_stays_in_view: bool,
    /// Draws the `focused` look even on what was pressed with a pointer. Otherwise only text fields have it then, and
    /// the rest have it once a key or a controller moves the focus.
    pub always_show_focus: bool,
    /// Never blinks.
    pub steady_caret: bool,
    /// How long a finger stays before it's holding rather than about to scroll. 0.4 seconds without one.
    pub hold: Option<Duration>,
    /// How many pixels a second something scrolls at most as it's dragged over the edge of, which it gets to after a few
    /// seconds. 8000 without one.
    pub fastest_pull: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
struct ScrollState {
    offset: f64,
    velocity: f32,
    seen: f64,
    stirred: f64,
    grown: f32,
}

const BAR_FADE: f32 = 0.3;
const BAR_GROWTH: f32 = 0.12;

impl ScrollState {
    fn shown(&self, now: f64, linger: f32) -> f32 {
        (1.0 - ((now - self.stirred) as f32 - linger) / BAR_FADE).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug)]
struct Seen {
    first: f64,
    last: f64,
    idled: f64,
    settled: bool,
    appeared: bool,
    moving: bool,
}

type Track = (NodeId, Axis);

struct Bound<M> {
    index: usize,
    action: Action<M>,
    asks: bool,
    private: bool,
    name: Option<Arc<str>>,
}

type Look<M> = Box<dyn Fn(&TextMenu) -> Element<M> + Send + Sync>;

struct Fade {
    from: Paint,
    to: Paint,
    started: f64,
    seconds: f32,
}

impl Fade {
    fn under_way(&self, now: f64) -> bool {
        self.from != self.to && now - self.started < self.seconds as f64
    }

    fn at(&self, now: f64) -> Paint {
        if !self.under_way(now) {
            return self.to;
        }
        let left = 1.0 - ((now - self.started) as f32 / self.seconds).clamp(0.0, 1.0);
        self.from.toward(&self.to, 1.0 - left * left * left)
    }
}

/// A button other than the main one, held on something that listens for it.
struct Held {
    button: PointerButton,
    target: NodeId,
    kind: PointerKind,
    last: Point,
    clicks: u32,
}

struct Presses {
    button: PointerButton,
    at: f64,
    position: Point,
    count: u32,
}

#[derive(Clone, Copy)]
struct Press {
    clicks: u32,
    celled: Option<Celled>,
    pointer: PointerId,
    start: Point,
    last: Point,
    kind: PointerKind,
    target: Option<NodeId>,
    /// What listens for it being let go of.
    lets_go: Option<NodeId>,
    captured: bool,
    dragging: Option<Track>,
    swiping: Option<Swiping>,
    /// How far it has been swiped.
    swiped: f32,
    selecting: bool,
    placing: Option<Placing>,
    thumb: Option<(Track, f32)>,
    pace: Pace,
    idle: f32,
    began: f64,
    exploring: bool,
    kept: bool,
    asking: Asking,
}

/// A finger that's held in a field carries the caret about. One that never moved it was there for the word.
#[derive(Clone, Copy)]
struct Placing {
    from: usize,
    moved: bool,
}

/// Whether a finger that's staying where it went down opens a menu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asking {
    /// It may yet.
    Waits,
    /// It moved, or there's no menu to open.
    Not,
    Opened,
}

/// What hears a swipe, and which of the ways it listens for that is.
#[derive(Clone, Copy)]
struct Swiping {
    id: NodeId,
    way: SwipeWay,
    from: Option<(Edge, f32)>,
}

enum MenuLook<M> {
    Usual,
    Own(Look<M>),
    Off,
}

const BLINK_SECONDS: f32 = 0.53;
const BLINKS: u32 = 20;

#[derive(Clone, Copy, Default)]
struct Blink {
    waited: f32,
    hidden: bool,
    blinks: u32,
}

enum Clipboard {
    Open,
    Kept { wanted: bool },
}

/// Something open that keeps the focus.
struct Scope {
    id: NodeId,
    /// What had the focus, to give it back.
    before: Option<NodeId>,
    /// The panel it's on, if it isn't the window.
    panel: Option<NodeId>,
}

/// An interface as it runs: it lays out the elements it's given, and remembers focus, scrolling and what components keep.
///
/// A window from `guipui-window` keeps one and hands it to `update`. A test makes its own, with no window. With the
/// `testing` feature it has methods to press, type and look for things as a person would:
///
/// ```
/// use guipui::element::{column, text};
/// use guipui::geometry::Size;
/// use guipui::ui::Ui;
///
/// let page = column().child(text("Press me").key("start").on_press("started"));
/// let mut ui = Ui::new(Size::new(200.0, 100.0), page);
/// assert_eq!(ui.click_key("start").messages, ["started"]);
/// ```
pub struct Ui<M> {
    root: Element<M>,
    size: Size,
    safe_area: Insets,
    covered: Vec<Rect>,
    keyboard: f32,
    fills_edges: bool,
    measure: Box<dyn TextMeasure>,
    /// The revision of `measure` that it's laid out with.
    measured: u64,
    tree: Tree<M>,
    layout: Layout<M>,
    rebuild: bool,
    stale: bool,
    scrolls: HashMap<Track, ScrollState>,
    focus: Option<NodeId>,
    focus_place: Option<Point>,
    last_in: IdMap<NodeId>,
    reading_on: bool,
    hover: Option<NodeId>,
    presses: Vec<Press>,
    /// For how many seconds something has been held where it scrolls what it's over.
    pulling: f32,
    pulled: Vec<Track>,
    /// How each thing with a transform was last shown, and since when.
    poses: HashMap<NodeId, (Projection, f64)>,
    lifted: Option<Lifted>,
    returning: Option<Returning>,
    pinching: Option<Pinching>,
    now: f64,
    seen: HashMap<NodeId, Seen>,
    options: Options,
    steered: bool,
    modifiers: Modifiers,
    told_hover: Option<NodeId>,
    told_focus: Option<NodeId>,
    told_places: HashMap<NodeId, Rect>,
    told_scrolls: HashMap<Track, ScrollInfo>,
    told_selection: Option<(NodeId, Selected)>,
    files_over: Option<(NodeId, Option<Point>)>,
    overlay: Option<Overlay>,
    shades: bool,
    reveals_caret: bool,
    /// Where a phone's keyboard has slid the caret to, in what the field lays out. It's drawn at the nearest letter.
    slid: Option<Point>,
    tab_leaves: Option<NodeId>,
    did: Option<Arc<str>>,
    proxy: Proxy,
    scrollbars: Option<Scrollbars>,
    hints: Option<Hints>,
    hinted: Option<(NodeId, f64)>,
    /// Pressed, so its hint has nothing more to say until something else is pointed at.
    hushed: Option<NodeId>,
    just_pressed: bool,
    pixel_snap: Option<f32>,
    platform: Box<dyn Platform>,
    marked: Option<Marked>,
    composing: Option<(NodeId, String)>,
    text_menu: Option<Opened>,
    text_menu_look: MenuLook<M>,
    redraw_text_menu: bool,
    shown_menu: Option<TextMenu>,
    /// How many times in a row it was laid out without coming to rest.
    restless: usize,
    pointer_at: Option<Point>,
    pressed_at: Option<(Point, f32)>,
    inspect: bool,
    edits: HashMap<NodeId, Edit>,
    linked: Vec<NodeId>,
    pointing: bool,
    profile_panel: Option<Panel>,
    /// Those with something on them, and where each was in the window.
    panels: Mounts,
    /// Each, and whether a pointer gets to it.
    panel_places: Vec<(usize, Way, bool)>,
    blink: Blink,
    whole_words: bool,
    edit_step: u64,
    fades: HashMap<NodeId, Fade>,
    scopes: Vec<Scope>,
    wishes: Vec<Wish>,
    asked: Vec<Wish>,
    autofocused: Vec<NodeId>,
    /// What took the focus as something opened, and may have to be scrolled to.
    unseen: Option<NodeId>,
    /// What had the focus as it was laid out.
    kept_for: Option<NodeId>,
    /// `GUIPUI_CHECK=1` has every layout compared with one made from nothing, in a debug build.
    #[cfg(debug_assertions)]
    checks: bool,
    clashes: Vec<Shortcut>,
    bar: Option<Track>,
    clicks: (f64, Point, u32),
    counted: Presses,
    preferences: Preferences,
    held: Vec<Held>,
    pressures: HashMap<PointerId, f32>,
    /// Each key that's down, with what was told of it, which has to be told when it comes up.
    keys_down: Vec<(Key, Vec<NodeId>)>,
    carried_out: Option<Vec<File>>,
    picked: Option<(usize, usize)>,
    by_finger: bool,
    undrawn: bool,
    keymap: Keymap,
    clipboard: Clipboard,
}

impl<M: Clone + 'static> Ui<M> {
    pub fn new(size: Size, root: Element<M>) -> Ui<M> {
        Ui {
            root,
            size,
            panels: Mounts::default(),
            panel_places: Vec::new(),
            safe_area: Insets::ZERO,
            covered: Vec::new(),
            keyboard: 0.0,
            fills_edges: false,
            measure: Box::new(FixedMeasure),
            measured: 0,
            tree: Tree::sized(size),
            layout: Layout::default(),
            rebuild: true,
            stale: true,
            scrolls: HashMap::new(),
            focus: None,
            focus_place: None,
            last_in: IdMap::default(),
            reading_on: false,
            hover: None,
            presses: Vec::new(),
            pulling: 0.0,
            pulled: Vec::new(),
            poses: HashMap::new(),
            lifted: None,
            returning: None,
            pinching: None,
            now: 0.0,
            seen: HashMap::new(),
            options: Options::default(),
            steered: false,
            modifiers: Modifiers::NONE,
            told_hover: None,
            told_focus: None,
            told_places: HashMap::new(),
            told_scrolls: HashMap::new(),
            told_selection: None,
            files_over: None,
            overlay: None,
            shades: true,
            reveals_caret: false,
            slid: None,
            tab_leaves: None,
            did: None,
            proxy: Proxy::default(),
            scrollbars: None,
            hints: None,
            hinted: None,
            hushed: None,
            just_pressed: false,
            pixel_snap: None,
            platform: Box::new(NoPlatform),
            marked: None,
            composing: None,
            text_menu: None,
            text_menu_look: MenuLook::Usual,
            redraw_text_menu: false,
            shown_menu: None,
            restless: 0,
            pointer_at: None,
            pressed_at: None,
            inspect: false,
            edits: HashMap::new(),
            linked: Vec::new(),
            pointing: false,
            profile_panel: None,
            blink: Blink::default(),
            whole_words: false,
            edit_step: 0,
            fades: HashMap::new(),
            scopes: Vec::new(),
            wishes: Vec::new(),
            asked: Vec::new(),
            autofocused: Vec::new(),
            unseen: None,
            kept_for: None,
            #[cfg(debug_assertions)]
            checks: std::env::var("GUIPUI_CHECK").is_ok_and(|told| told == "1"),
            clashes: Vec::new(),
            bar: None,
            clicks: (f64::NEG_INFINITY, Point::ZERO, 0),
            counted: Presses { button: PointerButton::Main, at: f64::NEG_INFINITY, position: Point::ZERO, count: 0 },
            held: Vec::new(),
            preferences: Preferences::default(),
            pressures: HashMap::new(),
            keys_down: Vec::new(),
            carried_out: None,
            picked: None,
            by_finger: false,
            undrawn: true,
            keymap: Keymap::default(),
            clipboard: Clipboard::Open,
        }
    }

    pub fn with_options(mut self, options: Options) -> Ui<M> {
        self.options = options;
        self
    }

    /// Has the arrow keys and a controller give nothing the focus while nothing has it, as when they steer a game behind the
    /// interface. Tab and the pointer still do, and a dialog or a menu that's open is moved round in as ever.
    /// A window of guipui's says this itself, by `App::moves`, so it's for a host of your own.
    pub fn steers_something_else(&mut self, steers: bool) {
        self.steered = steers;
    }

    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    pub fn with_measure(mut self, measure: impl TextMeasure + 'static) -> Ui<M> {
        self.set_measure(measure);
        self
    }

    /// What it measures text with, for working out sizes before anything is shown.
    pub fn measure(&self) -> &dyn TextMeasure {
        &*self.measure
    }

    pub fn set_hinting(&self, hinting: bool) {
        self.measure.set_hinting(hinting);
    }

    pub fn set_measure(&mut self, measure: impl TextMeasure + 'static) {
        self.measure = Box::new(measure);
        self.measured = self.measure.revision();
        self.tree.invalidate();
    }

    /// What to show from now on. Whatever has the same key or place as before keeps its focus, scrolling and state.
    pub fn set_root(&mut self, root: Element<M>) {
        self.root = root;
        self.rebuild = true;
        let open = self.scope().map(|index| self.layout.nodes[index].id);
        for wish in std::mem::take(&mut self.wishes) {
            let later = matches!(&wish, Wish::Focus(key) if self.waits_for_scope(key, open));
            if !later {
                self.grant(&wish);
            }
        }
        self.grant_shown();
    }

    /// In logical pixels.
    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.fit_room();
        }
    }

    /// A host calls this with what the system draws over at each edge, as a phone does its clock and camera. The interface
    /// stays clear of it, or is told of it by `cx.safe_area()` if it's to fill the edges.
    pub fn set_safe_area(&mut self, safe_area: Insets) {
        if safe_area != self.safe_area {
            self.safe_area = safe_area;
            self.fit_room();
        }
    }

    /// How much of each edge the system draws over, for what isn't a component to stay clear of it.
    pub fn safe_area(&self) -> Insets {
        self.safe_area
    }

    /// A host calls this with just where a phone's clock and camera are, if it knows. An interface that fills the edges can
    /// put things beside them, inside the safe area.
    pub fn set_covered(&mut self, covered: Vec<Rect>) {
        if covered != self.covered {
            self.covered = covered;
            self.fit_room();
        }
    }

    /// A host calls this with how much of the bottom the keyboard on the screen covers. The interface always stays above
    /// it, and what's typed in moves to where it can be seen.
    pub fn set_keyboard(&mut self, height: f32) {
        let rises = height > self.keyboard;
        if height == self.keyboard {
            return;
        }
        self.keyboard = height;
        self.fit_room();
        if rises && let Some(field) = self.typing() {
            self.scroll_into_view(field.id);
        }
    }

    /// Lets the interface draw under a phone's clock and camera. Pad what has to be clear of them with
    /// `cx.safe_area()`.
    pub fn set_fills_edges(&mut self, fills_edges: bool) {
        if fills_edges != self.fills_edges {
            self.fills_edges = fills_edges;
            self.fit_room();
        }
    }

    fn fit_room(&mut self) {
        // What the keyboard covers at the bottom is no longer the interface's to stay clear of.
        let clear = self.clear_edges();
        let bottom = (clear.bottom - self.keyboard).max(0.0);
        let told = if self.fills_edges { Insets { bottom, ..clear } } else { Insets::ZERO };
        let covered = if self.fills_edges { self.covered.clone() } else { Vec::new() };
        let screen = Screen { size: self.room().size(), safe_area: told, covered, keyboard: self.keyboard };
        self.tree.set_screen(screen);
        self.tree.invalidate();
        self.undrawn = true;
    }

    /// The part of the window the interface is laid out in.
    pub fn room(&self) -> Rect {
        if self.fills_edges { self.within(Insets { bottom: self.keyboard, ..Insets::ZERO }) } else { self.clear_room() }
    }

    /// The part of it nothing of the system's is over, where menus and the like are kept.
    fn clear_room(&self) -> Rect {
        let clear = self.clear_edges();
        self.within(Insets { bottom: clear.bottom.max(self.keyboard), ..clear })
    }

    /// Where a folding phone is open, its clock is a column in a corner, and the system would have everything begin under
    /// it. Staying beside it leaves far more room, and it's how the same phone has it folded.
    fn clear_edges(&self) -> Insets {
        let safe = self.safe_area;
        let is_column = |rect: &&Rect| rect.y <= 0.0 && rect.height > rect.width && rect.width >= CLOCK_COLUMN;
        let Some(clock) = self.covered.iter().find(is_column).filter(|_| safe.top > 0.0) else { return safe };
        let within = |rect: &Rect| rect.x >= clock.x && rect.right() <= clock.right();
        let at_right = clock.right() >= self.size.width;
        let corner = at_right || clock.x <= 0.0;
        if !corner || !self.covered.iter().all(within) || self.size.width < clock.width * 4.0 {
            return safe;
        }
        let top = safe.top.min(CORNER);
        if at_right {
            Insets { top, right: safe.right.max(clock.width), ..safe }
        } else {
            Insets { top, left: safe.left.max(clock.width), ..safe }
        }
    }

    fn within(&self, edges: Insets) -> Rect {
        Rect::new(0.0, 0.0, self.size.width, self.size.height).inset(edges)
    }

    /// A host calls this as it learns what the system is set to.
    pub fn set_preferences(&mut self, preferences: Preferences) {
        if preferences != self.preferences {
            self.preferences = preferences;
            self.tree.set_preferences(preferences);
            self.undrawn = true;
        }
    }

    pub(crate) fn click_seconds(&self) -> f64 {
        self.preferences.double_click.map_or(CLICK_SECONDS, |longest| longest.as_secs_f64())
    }

    pub(crate) fn hold_seconds(&self) -> f64 {
        self.options.hold.map_or(HOLD_SECONDS, |hold| hold.as_secs_f64())
    }

    pub fn preferences(&self) -> Preferences {
        self.preferences
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// Where everything is, in the order it's painted.
    pub fn layout(&mut self) -> &Layout<M> {
        self.refresh();
        &self.layout
    }

    /// Where the element with a key is in the window, if there is one, as it was laid out: a `transform` moves only what's
    /// shown. It has `&mut` as it first lays out whatever has changed.
    pub fn rect_of(&mut self, key: &str) -> Option<Rect> {
        self.layout().find(key).map(|node| node.rect)
    }

    /// How far the one with a key is scrolled, and how far it can be. Of a `grid` it's up and down.
    pub fn scroll_of(&mut self, key: &str) -> Option<ScrollInfo> {
        self.layout().find(key).and_then(|node| node.scroll)
    }

    /// The same one way, as for how far a `grid` is scrolled sideways.
    pub fn scroll_of_axis(&mut self, key: &str, axis: Axis) -> Option<ScrollInfo> {
        self.layout().find(key).and_then(|node| node.track(axis))
    }

    /// What the pointer is over, if it does anything.
    pub fn hovered(&self) -> Option<NodeId> {
        self.hover
    }

    /// Whether a key is down, as far as `Event::KeyChange` has said.
    pub fn is_held(&self, key: Key) -> bool {
        self.keys_down.iter().any(|(down, _)| *down == key)
    }

    /// Files a drag has just begun with, for a host to hand to the system.
    pub fn take_carried_out(&mut self) -> Option<Vec<File>> {
        self.carried_out.take()
    }

    pub fn pressed(&self) -> Option<NodeId> {
        self.presses
            .iter()
            .find(|press| press.dragging.is_none() && press.swiping.is_none())
            .and_then(|press| press.target)
    }

    /// Seconds since it first showed.
    pub fn age(&self, id: NodeId) -> f32 {
        self.seen.get(&id).map_or(0.0, |seen| (self.now - seen.first) as f32)
    }

    /// Showing one thing can move another, as when what opens is scrolled to. Cut short if it never comes to rest.
    fn refresh(&mut self) {
        let mut changed = false;
        for _ in 0..8 {
            changed |= self.settle();
            if self.is_at_rest() {
                break;
            }
        }
        if !changed {
            return;
        }
        self.restless = if self.is_at_rest() { 0 } else { self.restless + 1 };
        #[cfg(debug_assertions)]
        if self.checks
            && self.restless == 0
            && let Err(why) = self.check_layout()
        {
            panic!("what's shown isn't what it should be: {why}");
        }
    }

    fn is_at_rest(&self) -> bool {
        // Rows are made as they are laid out, so what they set off is only known then.
        let started = self.tree.components.states.waiting();
        let waits = started || self.stale || self.rebuild || self.redraw_text_menu || self.kept_for != self.focus;
        !waits && !self.tree.components.states.any_dirty() && !self.tree.needs_layout(self.room().size())
    }

    /// Returns whether anything was laid out or placed again.
    fn settle(&mut self) -> bool {
        let mut changed = std::mem::take(&mut self.stale);
        let revision = self.measure.revision();
        if std::mem::replace(&mut self.measured, revision) != revision {
            self.tree.invalidate();
            changed = true;
        }
        if self.kept_for != self.focus
            && let Some(left) = std::mem::replace(&mut self.kept_for, self.focus)
        {
            self.tree.left(left);
        }
        for update in self.proxy.take() {
            update.make(&mut self.tree.components.states);
        }
        if std::mem::take(&mut self.rebuild) {
            let _timing = profile::time(Phase::Render, "root");
            self.tree.reconcile_root(&self.root);
            changed = true;
        }
        self.follow_text_menu();
        if std::mem::take(&mut self.redraw_text_menu) {
            let menu = self.drawn_text_menu();
            self.tree.reconcile_over(menu.as_ref());
            changed = true;
        }
        // Effects run once the tree is up to date, and may change state, which renders again; a chain of them
        // that never settles is cut short.
        for _ in 0..8 {
            if self.tree.components.states.any_dirty() {
                let _timing = profile::time(Phase::Render, "changed state");
                self.tree.rerender();
                changed = true;
            }
            self.tree.components.states.commit();
            if !self.tree.components.states.any_dirty() {
                break;
            }
        }
        let stuck = self.stuck_to_end();
        let offset_of = |scrolls: &HashMap<Track, ScrollState>, id: NodeId, axis: Axis| {
            scrolls.get(&(id, axis)).filter(|_| !stuck.contains(&(id, axis))).map(|state| state.offset)
        };
        let room = self.room();
        if self.tree.needs_layout(room.size()) {
            let _timing = profile::time(Phase::Layout, "layout");
            let keep = self.focus;
            let scrolls = &self.scrolls;
            self.tree.layout(Pass {
                screen: room.size(),
                measure: &*self.measure,
                offsets: &|id, axis| offset_of(scrolls, id, axis),
                keep,
                snap: self.pixel_snap,
            });
            for (id, axis, offset) in self.tree.take_moved() {
                let state = self
                    .scrolls
                    .entry((id, axis))
                    .or_insert(ScrollState { stirred: self.now, ..ScrollState::default() });
                state.offset = offset;
            }
            changed = true;
        }
        if !changed {
            self.keep_focus_place();
            return false;
        }
        self.undrawn = true;
        let timing = profile::time(Phase::Layout, "places");
        let scrolls = &self.scrolls;
        let rooms = [room, self.clear_room()];
        let offsets = |id, axis| offset_of(scrolls, id, axis);
        let menu_for = self.menu_target();
        self.tree.snapshot(self.size, rooms, &offsets, self.pixel_snap, &mut self.layout, menu_for);
        drop(timing);
        self.keep_menu_clear();
        self.follow_values();
        self.follow_text_menu();
        self.sync_scopes();
        self.keep_focus_place();
        for (_, node) in self.layout.marked(Mark::Scrolls) {
            for info in node.tracks() {
                let fresh = ScrollState { stirred: self.now, ..ScrollState::default() };
                let state = self.scrolls.entry((node.id, info.axis)).or_insert(fresh);
                if state.offset != info.offset {
                    state.offset = info.offset;
                    state.velocity = 0.0;
                }
            }
        }
        for (_, node) in self.layout.marked(Mark::Timed) {
            let now = self.now;
            let new = Seen { first: now, last: now, idled: 0.0, settled: false, appeared: false, moving: false };
            self.seen.entry(node.id).or_insert(new).last = now;
        }
        self.follow_together();
        self.tree.components.states.remeasure();
        if let Some(id) = self.unseen.take() {
            self.scroll_into_view(id);
        }
        true
    }

    fn answer(&mut self, action: Action<M>) -> Response<M> {
        let mut messages = Vec::new();
        self.act(action, &mut messages);
        Response { messages, consumed: true }
    }

    fn act(&mut self, action: Action<M>, messages: &mut Vec<M>) {
        match action {
            Action::Send(message) => messages.push(message),
            Action::Compute(compute) => messages.push(compute()),
            Action::Update(update) => {
                update.make(&mut self.tree.components.states);
            }
            Action::SideEffect(effect) => (effect.0)(),
            Action::Batch(actions) => {
                for action in actions {
                    self.act(action, messages);
                }
            }
            Action::Told(told, words) => self.act(told(&words), messages),
            Action::Copy(text) => self.platform.write_clipboard(&text),
            Action::CopyMade(make) => self.platform.write_clipboard(&make()),
            Action::Wish(wish) => {
                self.asked.push(wish);
                self.undrawn = true;
            }
            Action::Text(command) => self.text_command(command, messages),
            Action::Restyle(change) => messages.extend(self.restyle_picked(&change).messages),
            Action::Heard | Action::Nothing => {}
        }
    }

    /// What everything is and says, as a screen reader is told it.
    pub fn access_tree(&mut self) -> Vec<crate::access::AccessNode> {
        self.refresh();
        let mut tree = crate::access::describe(&self.layout, self.focus, |index| !self.is_in_scope(index));
        if let Some(moved) = self.moved() {
            for told in &mut tree {
                let Some(index) = self.layout.index.get(&told.id).copied() else { continue };
                told.rect = self.shown_part(Some(&moved), index);
                told.whole = moved.shown(index, &told.whole).unwrap_or(Rect::ZERO);
            }
        }
        tree
    }

    /// Gives it a clipboard. Without one, copying and pasting do nothing.
    pub fn set_platform(&mut self, platform: impl Platform + 'static) {
        self.platform = Box::new(platform);
    }

    /// The clipboard the fields use, for an application to copy to as it updates. It's there in a browser too, which lets
    /// a page copy only as a key or button is pressed.
    pub fn clipboard(&mut self) -> &mut dyn Platform {
        &mut *self.platform
    }

    /// Changes components' state from another thread.
    pub fn proxy(&self) -> Proxy {
        self.proxy.clone()
    }

    /// Called when another thread has changed something, for the host to wake up and draw.
    pub fn set_waker(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.proxy.set_waker(wake);
    }

    fn chain(&self, id: Option<NodeId>) -> Vec<NodeId> {
        let mut chain = Vec::new();
        let mut current = id.and_then(|id| self.layout.index.get(&id).copied());
        while let Some(at) = current {
            chain.push(self.layout.nodes[at].id);
            current = self.layout.nodes[at].parent;
        }
        chain
    }

    fn present(&self, id: Option<NodeId>) -> Option<NodeId> {
        id.filter(|id| self.layout.index.contains_key(id))
    }

    fn report(&mut self, messages: &mut Vec<M>) {
        self.refresh();
        self.follow_hint();
        // What a text menu is open for is still being edited.
        let focus = self.text_menu.as_ref().and_then(|menu| menu.focus).or(self.focus);
        let (hover, focus) = (self.present(self.hover), self.present(focus));
        if hover != self.told_hover {
            let told = std::mem::replace(&mut self.told_hover, hover);
            self.tell(told, hover, |handlers| handlers.hover.as_ref(), messages);
        }
        // One that a handler has asked to go elsewhere is only passing.
        let passing = self.asked.iter().any(|wish| matches!(wish, Wish::Focus(_)));
        if focus != self.told_focus && !passing {
            let told = std::mem::replace(&mut self.told_focus, focus);
            self.tell(told, focus, |handlers| handlers.focus.as_ref(), messages);
            for (id, has) in [(told, false), (focus, true)] {
                let node = id.and_then(|id| self.layout.get(id));
                let own = node.and_then(|node| node.handlers.as_ref()?.own_focus.clone());
                if let (Some(id), Some(own)) = (id, own) {
                    let action = own(&has);
                    self.act(if has { action } else { self.at_once(id, action) }, messages);
                }
            }
        }
        self.tell_selection(messages);
        self.tell_places(messages);
    }

    fn tell_places(&mut self, messages: &mut Vec<M>) {
        let mut places = HashMap::new();
        let mut told = Vec::new();
        for (_, node) in self.layout.marked(Mark::Placed) {
            let Some(placed) = node.handlers.as_ref().and_then(|handlers| handlers.placed.as_ref()) else { continue };
            if self.told_places.get(&node.id) != Some(&node.rect) {
                told.push(placed(&node.rect));
            }
            places.insert(node.id, node.rect);
        }
        self.told_places = places;
        let mut scrolls = HashMap::new();
        for (_, node) in self.layout.marked(Mark::Scrolled) {
            let Some(scrolled) = node.handlers.as_ref().and_then(|handlers| handlers.scrolled.as_ref()) else {
                continue;
            };
            for info in node.tracks() {
                if self.told_scrolls.get(&(node.id, info.axis)) != Some(&info) {
                    told.push(scrolled(&info));
                }
                scrolls.insert((node.id, info.axis), info);
            }
        }
        self.told_scrolls = scrolls;
        told.into_iter().for_each(|action| self.act(action, messages));
    }

    /// Blinks the caret, given the seconds since this was last called, and says how soon to call it again. It rests
    /// after a while with nothing typed. A host that never calls this has a steady one.
    pub fn blink(&mut self, seconds: f32) -> Option<f32> {
        if self.options.steady_caret || self.editing().is_none() || self.blink.blinks >= BLINKS {
            return None;
        }
        self.blink.waited += seconds;
        if self.blink.waited >= BLINK_SECONDS {
            let Blink { hidden, blinks, .. } = self.blink;
            self.blink = Blink { waited: 0.0, hidden: !hidden, blinks: blinks + 1 };
            self.undrawn = true;
        }
        Some(BLINK_SECONDS - self.blink.waited)
    }

    /// Gives it something that happened, and returns the messages that raised.
    pub fn handle(&mut self, mut event: Event) -> Response<M> {
        let _timing = profile::time_named(Phase::Event, || event.name().into());
        self.wishes.clear();
        self.grant_asked();
        self.refresh();
        if !event.is_finite() {
            return Response::ignored();
        }
        if let Some(response) = self.panel_event(&event) {
            return response;
        }
        self.unbend(&mut event);
        self.follow_means(&event);
        // What it does may depend on what hearing of the focus changes.
        let mut before = Vec::new();
        if self.present(self.focus) != self.told_focus && self.text_menu.is_none() {
            self.report(&mut before);
            self.refresh();
        }
        let mut response = self.respond(event);
        self.report(&mut response.messages);
        response.messages.splice(0..0, before);
        response
    }

    fn respond(&mut self, event: Event) -> Response<M> {
        match event {
            Event::PointerDown { pointer, position, kind } => {
                self.pressed_at = Some((position, self.now as f32));
                self.count_press(PointerButton::Main, position, kind);
                self.pointer_down(pointer, position, kind)
            }
            Event::PointerMove { pointer, position, kind } => {
                self.pointer_at = Some(position);
                self.undrawn |= self.inspect || self.follows_pointer();
                if pointer == PointerId::MOUSE && !self.held.is_empty() {
                    return self.move_held(position);
                }
                self.pointer_move(pointer, position, kind)
            }
            Event::PointerUp { pointer, position } => {
                let response = self.pointer_up(pointer, position);
                self.pressures.remove(&pointer);
                self.just_pressed = true;
                response
            }
            Event::PointerCancel { pointer } => {
                self.pressures.remove(&pointer);
                self.pointer_cancel(pointer)
            }
            Event::Button { button, down: true, position, kind } => self.button_down(button, position, kind),
            Event::Button { button, position, .. } => self.button_up(button, position),
            Event::Pressure { pointer, pressure } => {
                self.pressures.insert(pointer, pressure.clamp(0.0, 1.0));
                Response::ignored()
            }
            Event::KeyChange(change) => self.key_change(change),
            Event::LetGo => self.let_go(),
            Event::Secondary { .. } if self.holds(PointerButton::Secondary) => Response::consumed(),
            Event::Secondary { position } => self.secondary(position),
            Event::Menu => self.menu(),
            Event::PointerLeave => {
                self.hover = None;
                self.pointer_at = None;
                self.undrawn |= self.follows_pointer();
                self.hover_bar(None);
                Response::ignored()
            }
            Event::Scroll { position, delta } => self.scroll_at(position, delta, false),
            Event::Notch { position, delta } => self.scroll_at(position, delta, true),
            Event::Pinch { position, by } => self.pinch_at(position, by),
            Event::Fling { position, velocity } => self.fling(position, velocity),
            Event::FilesOver { position } => self.files_at(position),
            Event::FilesLeft => self.files_moved(None),
            Event::FilesDropped { position, files } => self.files_dropped(position, &files),
            Event::Nav(_) if self.steered && !self.keys_are_taken() => Response::ignored(),
            Event::Nav(direction) => self.navigate(direction),
            Event::Activate => self.activate_focus(),
            Event::Back if self.lifted.is_some() => self.put_back(),
            Event::Back if self.text_menu.is_none() && self.drop_cursors() => Response::consumed(),
            Event::Back => self.back(),
            Event::Text(typed) if self.takes_shortcuts() => {
                let pressed = self.presses(&typed).pop();
                pressed.map_or_else(Response::consumed, |pressed| self.take_shortcut(pressed))
            }
            Event::Key(key) if self.takes_shortcuts() => {
                self.take_shortcut(Shortcut { key, modifiers: self.modifiers })
            }
            Event::Text(typed) => {
                let seen = self.presses(&typed).into_iter().next();
                self.seeing(seen, |ui| ui.edit_typed(&typed).unwrap_or_else(|| ui.typed(&typed)))
            }
            Event::Key(key) => {
                let pressed = Shortcut { key, modifiers: self.modifiers };
                self.seeing(Some(pressed), |ui| {
                    let copied = ui.copy_marked(&pressed);
                    copied.or_else(|| ui.edit_key(key)).unwrap_or_else(|| ui.key(key))
                })
            }
            Event::Compose(composing) if self.focused_entry().is_some() => self.compose_entry(&composing),
            Event::Compose(composing) => self.compose(composing).unwrap_or_else(Response::ignored),
            Event::Modifiers(modifiers) => {
                self.modifiers = modifiers;
                Response::ignored()
            }
        }
    }

    /// What `on_layout`, `on_hover` and the like have to say of an interface that has just been set. `handle` and `tick`
    /// say it too, so only a host that does neither, such as a test, has to ask.
    pub fn arrivals(&mut self) -> Vec<M> {
        let mut messages = Vec::new();
        self.report(&mut messages);
        messages
    }

    /// Moves time on, and returns the messages of whatever was waiting for it.
    pub fn tick(&mut self, seconds: f32) -> Vec<M> {
        if !seconds.is_finite() || seconds <= 0.0 {
            return Vec::new();
        }
        let _timing = profile::time(Phase::Event, "tick");
        self.wishes.clear();
        self.grant_asked();
        self.note_moving();
        self.now += seconds as f64;
        let mut tasks = self.tree.components.states.advance(self.now);
        tasks.extend(self.tree.components.states.animate(seconds, self.preferences.less_motion));
        for task in tasks {
            match task {
                Task::Update(update) => update.make(&mut self.tree.components.states),
                Task::SideEffect(effect) => (effect.0)(),
            }
        }
        self.refresh();
        self.grow_bars(seconds);
        for press in &mut self.presses {
            press.idle += seconds;
            press.pace.frame(self.now);
        }
        self.hold_text();
        let mut messages = self.hold_for_menu();
        let dragged: Vec<Track> = self.presses.iter().filter_map(|press| press.dragging).collect();
        let moving: Vec<(Track, f32)> = self
            .scrolls
            .iter()
            .filter(|(track, state)| state.velocity != 0.0 && !dragged.contains(track))
            .map(|(track, state)| (*track, state.velocity))
            .collect();
        for (track, velocity) in moving {
            let decayed = velocity * (-FRICTION * seconds).exp();
            let leftover = self.scroll_region(track, f64::from((velocity - decayed) / FRICTION));
            let state = self.scrolls.entry(track).or_default();
            let stopped = leftover != 0.0 || decayed.abs() < STOP_SPEED || self.layout.get(track.0).is_none();
            state.velocity = if stopped { 0.0 } else { decayed };
        }
        self.ease_paints();
        messages.extend(self.timed_messages());
        self.pull_held(seconds, &mut messages);
        self.pull_lifted(seconds, &mut messages);
        self.carry(seconds);
        self.follow_panels();
        self.tell_rested(&mut messages);
        self.report(&mut messages);
        messages
    }

    fn motions_heard(&self) -> Vec<(NodeId, bool)> {
        let heard = |node: &&Node<M>| {
            (node.motion.is_some() || node.part_motion.is_some())
                && node.handlers.as_ref().is_some_and(|handlers| handlers.rest.is_some())
        };
        self.with_interaction(|interaction| {
            let nodes = self.layout.marked(Mark::Moves).map(|(_, node)| node).filter(heard);
            nodes.map(|node| (node.id, pose_of(node, interaction).is_some_and(|pose| !pose.settled))).collect()
        })
    }

    fn note_moving(&mut self) {
        for (id, moving) in self.motions_heard() {
            if let Some(seen) = self.seen.get_mut(&id) {
                seen.moving |= moving;
            }
        }
    }

    fn tell_rested(&mut self, messages: &mut Vec<M>) {
        for (id, moving) in self.motions_heard() {
            let Some(seen) = self.seen.get_mut(&id) else { continue };
            let rested = std::mem::replace(&mut seen.moving, moving) && !moving;
            let handlers = self.layout.get(id).filter(|_| rested).and_then(|node| node.handlers.as_ref());
            if let Some(action) = handlers.and_then(|handlers| handlers.rest.clone()) {
                self.act(action, messages);
            }
        }
    }

    fn timed_messages(&mut self) -> Vec<M> {
        let now = self.now;
        let mut due = Vec::new();
        for (_, node) in self.layout.marked(Mark::Timed) {
            let Some(seen) = self.seen.get_mut(&node.id) else { continue };
            seen.last = now;
            let Some((delay, action)) = node.handlers.as_ref().and_then(|handlers| handlers.appear.as_ref()) else {
                continue;
            };
            if !seen.appeared && now - seen.first + seen.idled >= *delay as f64 {
                seen.appeared = true;
                due.push(action.clone());
            }
        }
        self.seen.retain(|_, seen| now - seen.last < MOTION_MEMORY);
        self.forget_edits();
        let tree = &self.tree;
        self.scrolls.retain(|(id, _), state| {
            if tree.holds(*id) {
                state.seen = now;
            }
            now - state.seen < SCROLL_MEMORY
        });
        let mut messages = Vec::new();
        due.into_iter().for_each(|action| self.act(action, &mut messages));
        messages
    }

    /// Seconds until something asked to happen after a while is due. A host that only draws on change should draw a
    /// frame then, having told `idle` of the time in between.
    pub fn next_timer(&mut self) -> Option<f32> {
        self.refresh();
        let appearing = self.layout.marked(Mark::Timed).filter_map(|(_, node)| {
            let (delay, _) = node.handlers.as_ref()?.appear.as_ref()?;
            match self.seen.get(&node.id) {
                Some(seen) if seen.appeared => None,
                Some(seen) => Some(*delay as f64 - (self.now - seen.first + seen.idled)),
                None => Some(*delay as f64),
            }
        });
        let next = appearing.chain(self.tree.components.states.next_due()).min_by(f64::total_cmp)?;
        Some(next.max(0.0) as f32)
    }

    /// Time that went by between frames beyond what `tick` is given. It counts for timers, but not for movement, which
    /// would jump.
    pub fn idle(&mut self, seconds: f32) {
        let seconds = seconds.max(0.0) as f64;
        self.clicks.0 -= seconds;
        self.counted.at -= seconds;
        self.tree.components.states.idle(seconds);
        self.seen.values_mut().filter(|seen| seen.settled).for_each(|seen| seen.idled += seconds);
    }

    /// Whether there's anything to draw that the last frame didn't show.
    pub fn needs_frame(&mut self) -> bool {
        let animating = self.animating();
        self.undrawn |= self.tree.components.states.take_moved();
        let focus = self.text_menu.as_ref().and_then(|menu| menu.focus).or(self.focus);
        let untold = self.present(self.hover) != self.told_hover || self.present(focus) != self.told_focus;
        animating || self.undrawn || self.panels_moved() || untold || (1..RESTLESS).contains(&self.restless)
    }

    /// Whether anything is moving, and will need another frame.
    pub fn animating(&mut self) -> bool {
        self.refresh();
        let coasting = self.coasting();
        let shading = self.shown_overlay().is_some_and(|overlay| overlay.effect.moves)
            || self.with_interaction(|interaction| {
                let mut nodes = self.layout.marked(Mark::Shades).filter(|_| self.shades);
                nodes.any(|(index, node)| {
                    effect_of(node, interaction).is_some_and(|effect| effect.moves) && self.is_shown(index)
                })
            });
        let moving = self.with_interaction(|interaction| {
            let nodes =
                self.layout.marked(Mark::Moves).filter(|(_, node)| node.motion.is_some() || node.part_motion.is_some());
            nodes.filter_map(|(_, node)| pose_of(node, interaction)).any(|pose| !pose.settled)
        });
        self.ease_paints();
        let hint_due = self.hints.zip(self.hinted).is_some_and(|(style, (_, since))| {
            // One more frame once the wait is over.
            self.now - since < style.delay as f64 + 0.05
        });
        let holding = self.presses.iter().any(|press| {
            !press.kind.is_precise() && !press.selecting && self.now - press.began < self.hold_seconds() + 0.05
        });
        // Whether a finger has stopped can only be told as time goes by.
        let dragging = self.presses.iter().any(|press| press.dragging.is_some() || press.swiping.is_some());
        let easing = dragging
            || holding
            || hint_due
            || self.bars_changing()
            || self.fades.values().any(|fade| fade.under_way(self.now));
        let playing = self.tree.components.states.animating();
        coasting
            || self.lifted_scrolls()
            || self.carrying()
            || self.pulled().is_some_and(|(_, pulled)| !pulled.is_empty())
            || shading
            || moving
            || easing
            || playing
            || self.settling()
            || self.tree.components.states.waiting()
            || self.proxy.waiting()
    }
}
