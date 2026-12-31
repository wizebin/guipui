//! What an interface is made of: `column`, `row`, `text`, `input` and the rest, and everything an `Element` can be told.

use std::fmt;
use std::ops;
use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;

use crate::access::{Live, Range, Role, Semantics};
use crate::command::Command;
use crate::component::{Action, IntoAction, Mapped, Mapping, Provided, Render};
use crate::event::{
    CellEvent, Direction, FilesOver, ItemEnd, ItemOver, Key, KeyChange, Pinch, PointerButton, PointerEvent,
    ScrollEvent, Shortcut, Swipe, SwipeWay,
};
use crate::file::File;
use crate::geometry::{Axis, Edge, Insets, Point, Rect, Size};
use crate::group::Group;
use crate::id::{NodeId, maker};
use crate::native::{Data, Native};
use crate::paint::canvas::{Canvas, Painter};
use crate::paint::image::{ImageId, ImageSource, Svg};
use crate::paint::shader::Effect;
use crate::paint::stroke::{Stroke, Strokes};
use crate::paint::{
    Blend, Border, Color, Corners, Gradient, Look, Material, Outline, Paint, Pose, Shadow, Sides, StatePaint, Transform,
};
use crate::platform::{Cursor, Keyboard};
use crate::style::{Align, Float, Justify, Length, Number, Style, TextAlign};
use crate::text::commands::SeenKey;
use crate::text::line::TextLine;
use crate::text::plugin::{Edits, Plugin};
use crate::text::rich::{HOLE, RichText, Selected, Spans, TextSpan, TextStyle};
use crate::text::words::IntoText;
use crate::tracks::Tracks;
use crate::ui::layout::{Place, ScrollInfo};

pub type RowBuilder<M> = Arc<dyn Fn(usize) -> Element<M> + Send + Sync>;
pub type CellBuilder<M> = Arc<dyn Fn(usize, usize) -> Element<M> + Send + Sync>;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MotionInput {
    pub age: f32,
    pub time: f32,
    pub focused: bool,
    pub hovered: bool,
    pub pressed: bool,
    /// The element's, before anything moves it.
    pub size: Size,
    /// From the element's corner, before anything moves it, and wherever in the window it is.
    pub pointer: Option<Point>,
    /// The last press anywhere in the window, from the same corner, and its `time`.
    pub pressed_at: Option<(Point, f32)>,
    /// The person asked their system for less movement. A motion that comes to rest by its `age` is shown at rest
    /// already. Hold anything else still.
    pub less_motion: bool,
}

#[derive(Clone)]
pub enum Shading {
    Still(Box<Effect>),
    By(Arc<dyn Fn(&MotionInput) -> Effect + Send + Sync>),
}

impl PartialEq for Shading {
    fn eq(&self, other: &Shading) -> bool {
        match (self, other) {
            (Shading::Still(one), Shading::Still(other)) => one == other,
            _ => false,
        }
    }
}

pub type Motion = Arc<dyn Fn(&MotionInput) -> Pose + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Truncate {
    #[default]
    None,
    End,
    Middle,
    /// Without an ellipsis.
    Clip,
}

type Feature = ([u8; 4], u32);

/// What's asked of a font that can do more than draw its letters, each by its four letters in OpenType, such as `tnum`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Features(Option<Arc<[Feature]>>);

impl Features {
    pub fn with(&self, name: [u8; 4], value: u32) -> Features {
        let kept = self.iter().filter(|(other, _)| *other != name);
        Features(Some(kept.chain([(name, value)]).collect()))
    }

    pub fn iter(&self) -> impl Iterator<Item = ([u8; 4], u32)> {
        self.0.iter().flat_map(|features| features.iter().copied())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextContent {
    pub text: Arc<str>,
    pub size: f32,
    pub font: Option<Arc<str>>,
    pub weight: u16,
    pub align: TextAlign,
    pub truncate: Truncate,
    /// None is the usual, which is 1.2.
    pub line_height: Option<f32>,
    pub paragraph_space: f32,
    pub features: Features,
    pub spans: Option<Spans>,
}

impl TextContent {
    pub fn new(text: impl Into<Arc<str>>) -> TextContent {
        TextContent {
            text: text.into(),
            size: 16.0,
            font: None,
            weight: 400,
            align: TextAlign::Start,
            truncate: Truncate::None,
            line_height: None,
            paragraph_space: 0.0,
            features: Features::default(),
            spans: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub indent: Arc<str>,
    pub comment: Option<Arc<str>>,
}

impl Default for Code {
    fn default() -> Code {
        Code { indent: "    ".into(), comment: Some("//".into()) }
    }
}

#[derive(Clone, PartialEq)]
pub struct InputContent {
    pub text: TextContent,
    pub placeholder: Option<Arc<str>>,
    pub placeholder_color: Option<Color>,
    pub masked: bool,
    pub verbatim: bool,
    pub keyboard: Keyboard,
    pub multiline: bool,
    pub group: Option<Arc<str>>,
    pub code: Option<Code>,
    /// Its styles are edited along with its text.
    pub rich: bool,
    pub enter_submits: bool,
}

impl fmt::Debug for InputContent {
    fn fmt(&self, words: &mut fmt::Formatter) -> fmt::Result {
        let text: &dyn fmt::Debug = if self.masked { &"(masked)" } else { &self.text };
        let mut shown = words.debug_struct("InputContent");
        shown.field("text", text).field("placeholder", &self.placeholder).field("masked", &self.masked);
        shown.field("verbatim", &self.verbatim).field("keyboard", &self.keyboard);
        shown.field("multiline", &self.multiline).field("group", &self.group).field("code", &self.code);
        shown.field("rich", &self.rich).field("enter_submits", &self.enter_submits).finish()
    }
}

/// What an element of your own has being typed in it, for the keyboard, an input method and a screen reader to know of.
/// It hears what's typed with `on_text`, `on_key` and `on_compose`, and what's pasted with `on_paste`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextEntry {
    pub text: Arc<str>,
    pub anchor: usize,
    pub caret: usize,
    pub multiline: bool,
    /// Where the caret is, from the element's corner.
    pub caret_area: Rect,
    /// Where each line is, from the corner of `lines_area`, which is from the element's. A screen reader needs these to
    /// follow along.
    pub lines: Arc<[TextLine]>,
    pub lines_area: Rect,
}

/// Text a phone's keyboard or an input method changed in a `TextEntry`, and what it selected after.
#[derive(Clone, Debug, PartialEq)]
pub struct Replaced {
    pub part: ops::Range<usize>,
    pub with: String,
    pub anchor: usize,
    pub caret: usize,
}

const LINK_LIT: Color = Color::srgb(0.5, 0.5, 0.5).with_alpha(0.25);
const LINK_RADIUS: f32 = 3.0;

pub(crate) const MASK: char = '•';

impl InputContent {
    pub fn is_empty(&self) -> bool {
        self.text.text.is_empty()
    }

    pub fn shown(&self) -> TextContent {
        let text: Arc<str> = match (&self.placeholder, self.masked) {
            (Some(placeholder), _) if self.is_empty() => placeholder.clone(),
            (_, true) => self.text.text.graphemes(true).map(|_| MASK).collect::<String>().into(),
            (_, false) => self.text.text.clone(),
        };
        let spans = self.text.spans.clone().filter(|_| !self.masked && !self.is_empty());
        TextContent { text, spans, ..self.text.clone() }
    }

    pub fn shown_index(&self, index: usize) -> usize {
        match self.masked {
            true => self.text.text[..index].graphemes(true).count() * MASK.len_utf8(),
            false => index,
        }
    }

    pub fn text_index(&self, index: usize) -> usize {
        match self.masked {
            true => {
                let ends = self.text.text.grapheme_indices(true).map(|(start, _)| start);
                ends.chain([self.text.text.len()]).nth(index / MASK.len_utf8()).unwrap_or(self.text.text.len())
            }
            false => index.min(self.text.text.len()),
        }
    }
}

/// How a list lays out what it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rows {
    /// Each is as tall as the list says.
    Even,
    /// Each is as tall as what's in it.
    Fitted,
    /// As many beside each other as fit at `min` wide or more.
    Tiled { min: f32 },
}

#[derive(Clone)]
pub enum Kind<M> {
    Line {
        axis: Axis,
    },
    Wrap {
        axis: Axis,
    },
    Tiles {
        min: f32,
    },
    Stack,
    Scroll {
        axis: Axis,
    },
    List {
        axis: Axis,
        count: usize,
        extent: f32,
        rows: Rows,
        build: RowBuilder<M>,
    },
    Grid {
        rows: Tracks,
        columns: Tracks,
        pinned_rows: usize,
        pinned_columns: usize,
        /// How many of the first rows aren't counted when a row is asked for.
        headings: usize,
        build: CellBuilder<M>,
    },
    Text(TextContent),
    /// Lies over some of the text it's in, as a link does.
    Part(ops::Range<usize>),
    Input(InputContent),
    Image(ImageSource),
    Strokes(Strokes),
    Component(Arc<dyn Render<M>>),
    Hole,
}

#[derive(Clone)]
pub struct Handlers<M> {
    pub(crate) press: Option<Action<M>>,
    pub(crate) nav: Option<Steered<M>>,
    pub(crate) let_go: Option<Action<M>>,
    pub(crate) text: Option<Changed<M>>,
    pub(crate) key: Option<Pressed<M>>,
    pub(crate) back: Option<Action<M>>,
    pub(crate) appear: Option<(f32, Action<M>)>,
    pub(crate) rest: Option<Action<M>>,
    pub(crate) placed: Option<Placed<M>>,
    pub(crate) scrolled: Option<Told<ScrollInfo, M>>,
    pub(crate) hover: Option<Toggled<M>>,
    pub(crate) focus: Option<Toggled<M>>,
    pub(crate) own_focus: Option<Toggled<M>>,
    pub(crate) files_over: Option<FilesMoved<M>>,
    pub(crate) drop: Option<Received<M>>,
    pub(crate) pointer: Option<Followed<M>>,
    pub(crate) track: Option<Followed<M>>,
    pub(crate) buttons: Vec<(PointerButton, Followed<M>)>,
    pub(crate) double: Option<Action<M>>,
    pub(crate) key_change: Option<KeyChanged<M>>,
    pub(crate) carry: Option<Carries>,
    pub(crate) item: Option<Arc<str>>,
    pub(crate) cells: Option<Told<CellEvent, M>>,
    pub(crate) item_lifted: Option<Told<bool, M>>,
    pub(crate) item_let_go: Option<Told<ItemEnd, M>>,
    pub(crate) item_over: Option<ItemMoved<M>>,
    pub(crate) item_drop: Option<Told<ItemOver, M>>,
    pub(crate) pinch: Option<Told<Pinch, M>>,
    pub(crate) scroll: Option<Scrolled<M>>,
    pub(crate) swipes: Vec<Swiper<M>>,
    pub(crate) shortcuts: Vec<(Shortcut, Action<M>)>,
    pub(crate) change: Option<Changed<M>>,
    pub(crate) submit: Option<Action<M>>,
    pub(crate) dismiss: Option<Action<M>>,
    pub(crate) context: Option<Located<M>>,
    pub(crate) adjust: Option<Adjusted<M>>,
    pub(crate) actions: Vec<NamedAction<M>>,
    pub(crate) commands: Vec<Command<M>>,
    pub(crate) shortcut: Option<Arc<dyn Fn(Shortcut) -> Action<M> + Send + Sync>>,
    pub(crate) keys: Option<KeysSeen<M>>,
    pub(crate) plugins: Vec<Plugin>,
    pub(crate) link: Option<Changed<M>>,
    pub(crate) edited: Option<Told<Edits, M>>,
    pub(crate) rich: Option<Told<RichText, M>>,
    pub(crate) selected: Option<Told<Selected, M>>,
    pub(crate) compose: Option<Changed<M>>,
    pub(crate) paste: Option<Changed<M>>,
    pub(crate) replaced: Option<Told<Replaced, M>>,
    pub(crate) told: Vec<(Arc<str>, Told<Data, M>)>,
}

#[derive(Clone)]
pub struct NamedAction<M> {
    pub name: Arc<str>,
    pub description: Arc<str>,
    pub action: Action<M>,
}

pub type Adjusted<M> = Arc<dyn Fn(f32) -> Action<M> + Send + Sync>;

pub type Located<M> = Arc<dyn Fn(Point) -> Action<M> + Send + Sync>;

pub type Pressed<M> = Arc<dyn Fn(Key) -> Option<Action<M>> + Send + Sync>;
pub type Steered<M> = Arc<dyn Fn(Direction) -> Option<Action<M>> + Send + Sync>;

pub type KeysSeen<M> = Arc<dyn Fn(&SeenKey) -> Action<M> + Send + Sync>;

pub type Told<What, M> = Arc<dyn Fn(&What) -> Action<M> + Send + Sync>;

pub type Changed<M> = Arc<dyn Fn(&str) -> Action<M> + Send + Sync>;

pub type Followed<M> = Arc<dyn Fn(&PointerEvent) -> Action<M> + Send + Sync>;

pub type KeyChanged<M> = Arc<dyn Fn(&KeyChange) -> Action<M> + Send + Sync>;

pub type Carries = Arc<dyn Fn() -> Vec<File> + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Swiper<M> {
    pub(crate) way: SwipeWay,
    /// Only from this near to that side.
    pub(crate) from: Option<(Edge, f32)>,
    pub(crate) follow: Swiped<M>,
}

pub type Swiped<M> = Arc<dyn Fn(&Swipe) -> Action<M> + Send + Sync>;

pub type Scrolled<M> = Arc<dyn Fn(&ScrollEvent) -> Action<M> + Send + Sync>;

pub type ItemMoved<M> = Arc<dyn Fn(Option<&ItemOver>) -> Action<M> + Send + Sync>;
pub type FilesMoved<M> = Arc<dyn Fn(Option<&FilesOver>) -> Action<M> + Send + Sync>;
pub type Received<M> = Arc<dyn Fn(&[File], &FilesOver) -> Action<M> + Send + Sync>;

pub type Placed<M> = Arc<dyn Fn(Rect) -> Action<M> + Send + Sync>;
pub type Toggled<M> = Arc<dyn Fn(bool) -> Action<M> + Send + Sync>;

type Join<Heard> = fn(Heard, Heard) -> Heard;

/// How two handlers of the same thing become one, which a component can say as its messages last long enough for it.
pub struct Joins<M> {
    toggled: Join<Toggled<M>>,
    files_over: Join<FilesMoved<M>>,
    placed: Join<Placed<M>>,
    told: Join<Told<ScrollInfo, M>>,
    steered: Join<Steered<M>>,
    pressed: Join<Pressed<M>>,
    scrolled: Join<Scrolled<M>>,
    located: Join<Located<M>>,
}

impl<M: 'static> Joins<M> {
    /// What only tells of something goes to both. What can be left alone goes to the inner one if it is.
    pub(crate) fn new() -> Joins<M> {
        Joins {
            toggled: |outer, inner| Arc::new(move |now| Action::Batch(vec![inner(now), outer(now)])),
            files_over: |outer, inner| Arc::new(move |over| Action::Batch(vec![inner(over), outer(over)])),
            placed: |outer, inner| Arc::new(move |at| Action::Batch(vec![inner(at), outer(at)])),
            told: |outer, inner| Arc::new(move |info| Action::Batch(vec![inner(info), outer(info)])),
            steered: |outer, inner| Arc::new(move |way| outer(way).or_else(|| inner(way))),
            pressed: |outer, inner| Arc::new(move |key| outer(key).or_else(|| inner(key))),
            scrolled: |outer, inner| Arc::new(move |event| outer(event).or_else(|| inner(event))),
            located: |outer, inner| Arc::new(move |at| outer(at).or_else(|| inner(at))),
        }
    }
}

fn both<Heard: Clone>(outer: &Option<Heard>, inner: &Option<Heard>, join: Join<Heard>) -> Option<Heard> {
    match (outer, inner) {
        (Some(outer), Some(inner)) => Some(join(outer.clone(), inner.clone())),
        (outer, inner) => outer.clone().or_else(|| inner.clone()),
    }
}

impl<M: Clone> Handlers<M> {
    /// Those put on a component go over its own.
    fn over(&self, inner: &Handlers<M>, joins: &Joins<M>) -> Handlers<M> {
        Handlers {
            press: self.press.clone().or_else(|| inner.press.clone()),
            nav: both(&self.nav, &inner.nav, joins.steered),
            let_go: self.let_go.clone().or_else(|| inner.let_go.clone()),
            text: self.text.clone().or_else(|| inner.text.clone()),
            key: both(&self.key, &inner.key, joins.pressed),
            back: self.back.clone().or_else(|| inner.back.clone()),
            appear: self.appear.clone().or_else(|| inner.appear.clone()),
            rest: self.rest.clone().or_else(|| inner.rest.clone()),
            placed: both(&self.placed, &inner.placed, joins.placed),
            scrolled: both(&self.scrolled, &inner.scrolled, joins.told),
            hover: both(&self.hover, &inner.hover, joins.toggled),
            focus: both(&self.focus, &inner.focus, joins.toggled),
            own_focus: both(&self.own_focus, &inner.own_focus, joins.toggled),
            files_over: both(&self.files_over, &inner.files_over, joins.files_over),
            drop: self.drop.clone().or_else(|| inner.drop.clone()),
            pointer: self.pointer.clone().or_else(|| inner.pointer.clone()),
            track: self.track.clone().or_else(|| inner.track.clone()),
            double: self.double.clone().or_else(|| inner.double.clone()),
            key_change: self.key_change.clone().or_else(|| inner.key_change.clone()),
            carry: self.carry.clone().or_else(|| inner.carry.clone()),
            item: self.item.clone().or_else(|| inner.item.clone()),
            cells: self.cells.clone().or_else(|| inner.cells.clone()),
            item_lifted: self.item_lifted.clone().or_else(|| inner.item_lifted.clone()),
            item_let_go: self.item_let_go.clone().or_else(|| inner.item_let_go.clone()),
            item_over: self.item_over.clone().or_else(|| inner.item_over.clone()),
            item_drop: self.item_drop.clone().or_else(|| inner.item_drop.clone()),
            pinch: self.pinch.clone().or_else(|| inner.pinch.clone()),
            scroll: both(&self.scroll, &inner.scroll, joins.scrolled),
            change: self.change.clone().or_else(|| inner.change.clone()),
            submit: self.submit.clone().or_else(|| inner.submit.clone()),
            dismiss: self.dismiss.clone().or_else(|| inner.dismiss.clone()),
            context: both(&self.context, &inner.context, joins.located),
            adjust: self.adjust.clone().or_else(|| inner.adjust.clone()),
            shortcut: self.shortcut.clone().or_else(|| inner.shortcut.clone()),
            keys: self.keys.clone().or_else(|| inner.keys.clone()),
            link: self.link.clone().or_else(|| inner.link.clone()),
            edited: self.edited.clone().or_else(|| inner.edited.clone()),
            rich: self.rich.clone().or_else(|| inner.rich.clone()),
            selected: self.selected.clone().or_else(|| inner.selected.clone()),
            compose: self.compose.clone().or_else(|| inner.compose.clone()),
            paste: self.paste.clone().or_else(|| inner.paste.clone()),
            replaced: self.replaced.clone().or_else(|| inner.replaced.clone()),
            buttons: self.buttons.iter().chain(&inner.buttons).cloned().collect(),
            swipes: self.swipes.iter().chain(&inner.swipes).cloned().collect(),
            shortcuts: self.shortcuts.iter().chain(&inner.shortcuts).cloned().collect(),
            actions: self.actions.iter().chain(&inner.actions).cloned().collect(),
            commands: self.commands.iter().chain(&inner.commands).cloned().collect(),
            plugins: self.plugins.iter().chain(&inner.plugins).cloned().collect(),
            told: self.told.iter().chain(&inner.told).cloned().collect(),
        }
    }
}

impl<M> Default for Handlers<M> {
    fn default() -> Handlers<M> {
        Handlers {
            press: None,
            nav: None,
            let_go: None,
            text: None,
            key: None,
            back: None,
            appear: None,
            rest: None,
            placed: None,
            scrolled: None,
            hover: None,
            focus: None,
            own_focus: None,
            files_over: None,
            drop: None,
            pointer: None,
            track: None,
            buttons: Vec::new(),
            swipes: Vec::new(),
            double: None,
            key_change: None,
            carry: None,
            item: None,
            cells: None,
            item_lifted: None,
            item_let_go: None,
            item_over: None,
            item_drop: None,
            pinch: None,
            scroll: None,
            shortcuts: Vec::new(),
            change: None,
            submit: None,
            dismiss: None,
            context: None,
            adjust: None,
            actions: Vec::new(),
            commands: Vec::new(),
            shortcut: None,
            keys: None,
            plugins: Vec::new(),
            link: None,
            edited: None,
            rich: None,
            selected: None,
            compose: None,
            paste: None,
            replaced: None,
            told: Vec::new(),
        }
    }
}

/// A part of an interface, as plain data. `M` is the application's message, which its handlers give back.
///
/// Make one with [`column()`], [`row`], [`text`], [`input`], [`list`] and the rest here, or a ready-made control from
/// `guipui-widgets`, then add to it with these methods.
#[derive(Clone)]
pub struct Element<M> {
    pub(crate) kind: Kind<M>,
    pub(crate) style: Style,
    pub(crate) paint: Paint,
    pub(crate) states: Option<Box<StatePaint>>,
    pub(crate) key: Option<String>,
    /// The component that gave it the key.
    pub(crate) maker: NodeId,
    pub(crate) children: Vec<Element<M>>,
    pub(crate) handlers: Option<Box<Handlers<M>>>,
    pub(crate) focusable: bool,
    pub(crate) blocks_pointer: bool,
    pub(crate) motion: Option<Motion>,
    pub(crate) transform: Option<Transform>,
    pub(crate) group: Option<Group>,
    pub(crate) clips: bool,
    pub(crate) cursor: Option<Cursor>,
    pub(crate) semantics: Option<Box<Semantics>>,
    pub(crate) hint: Option<Arc<str>>,
    pub(crate) selectable: bool,
    pub(crate) bare: bool,
    pub(crate) sticks: bool,
    pub(crate) culls: bool,
    pub(crate) selection_group: bool,
    pub(crate) selection_column: Option<usize>,
    pub(crate) transition: Option<f32>,
    pub(crate) focus_scope: bool,
    pub(crate) autofocus: bool,
    pub(crate) place: Option<Place>,
    pub(crate) effect: Option<Shading>,
    pub(crate) entry: Option<Box<TextEntry>>,
    pub(crate) native: Option<Arc<Native>>,
    pub(crate) provides: Vec<Provided>,
}

/// Its children one under another. A plain box is one of these too.
pub fn column<M>() -> Element<M> {
    Element::from_kind(Kind::Line { axis: Axis::Vertical })
}

/// Its children side by side.
pub fn row<M>() -> Element<M> {
    Element::from_kind(Kind::Line { axis: Axis::Horizontal })
}

/// Side by side, starting another line when there's no more room.
pub fn wrap<M>() -> Element<M> {
    Element::from_kind(Kind::Wrap { axis: Axis::Horizontal })
}

/// Equal columns, as many as fit at `min` wide or more.
pub fn tiles<M>(min: impl Number) -> Element<M> {
    Element::from_kind(Kind::Tiles { min: min.to_f32() })
}

/// Its children on top of each other, the last in front.
pub fn stack<M>() -> Element<M> {
    Element::from_kind(Kind::Stack)
}

/// A column that scrolls. Everything in it is made, so use `list` for hundreds of rows or more.
pub fn scroll<M>() -> Element<M> {
    Element::from_kind(Kind::Scroll { axis: Axis::Vertical })
}

/// A row that scrolls.
pub fn hscroll<M>() -> Element<M> {
    Element::from_kind(Kind::Scroll { axis: Axis::Horizontal })
}

/// Any number of rows that are all `extent` tall, of which only those near the view are made. `build` is given the place
/// of each, and is called again as it's scrolled near.
pub fn list<M>(
    count: usize,
    extent: impl Number,
    build: impl Fn(usize) -> Element<M> + Send + Sync + 'static,
) -> Element<M> {
    list_of(count, extent.to_f32(), Rows::Even, Arc::new(build))
}

/// A `list` whose rows are each as tall as what's in them, as for messages. `guess` is about how tall one is, for the
/// scrollbar to go by until it's been seen. What's being read stays where it is as rows come and go around it or change
/// their size, for which each needs a `key` of its own. Give the list a height, or have it fill what it's in.
pub fn uneven_list<M>(
    count: usize,
    guess: impl Number,
    build: impl Fn(usize) -> Element<M> + Send + Sync + 'static,
) -> Element<M> {
    list_of(count, guess.to_f32(), Rows::Fitted, Arc::new(build))
}

/// Any number of tiles that are all `extent` tall, as many across as fit at `min` wide or more, of which only those near the
/// view are made. `tiles` is the same with all of them made.
pub fn tile_list<M>(
    count: usize,
    min: impl Number,
    extent: impl Number,
    build: impl Fn(usize) -> Element<M> + Send + Sync + 'static,
) -> Element<M> {
    list_of(count, extent.to_f32(), Rows::Tiled { min: min.to_f32() }, Arc::new(build))
}

fn list_of<M>(count: usize, extent: f32, rows: Rows, build: RowBuilder<M>) -> Element<M> {
    Element::from_kind(Kind::List { axis: Axis::Vertical, count, extent, rows, build })
}

/// Cells that scroll both ways, of which only those near the view are made. `.pin(..)` keeps the first few in place.
pub fn grid<M>(
    rows: Tracks,
    columns: Tracks,
    cell: impl Fn(usize, usize) -> Element<M> + Send + Sync + 'static,
) -> Element<M> {
    Element::from_kind(Kind::Grid {
        rows,
        columns,
        pinned_rows: 0,
        pinned_columns: 0,
        headings: 0,
        build: Arc::new(cell),
    })
}

/// Words that wrap to the room they have. `.truncate()` keeps them to a line. `rich` is for several styles.
pub fn text<M, Words>(text: impl IntoText<Words>) -> Element<M> {
    Element::from_kind(Kind::Text(TextContent::new(text.into_text())))
}

/// Text whose parts look different from each other.
pub fn rich<M>(text: impl Into<RichText>) -> Element<M> {
    let rich = text.into();
    let spans = Spans::from(rich.spans());
    Element::from_kind(Kind::Text(TextContent { spans: Some(spans), ..TextContent::new(rich.text()) }))
}

/// A field to type in. It changes nothing itself: `on_change` offers the new text, and the application gives it back as
/// the next `value`.
pub fn input<M>(value: impl Into<String>) -> Element<M> {
    let text = TextContent::new(value.into());
    let content = InputContent {
        text,
        placeholder: None,
        placeholder_color: None,
        masked: false,
        verbatim: false,
        keyboard: Keyboard::Words,
        multiline: false,
        group: None,
        code: None,
        rich: false,
        enter_submits: false,
    };
    let mut element = Element::from_kind(Kind::Input(content));
    element.focusable = true;
    element.clips = true;
    element
}

/// A field of text with styles in it. `on_rich_change` is told what it would become after each edit.
pub fn rich_input<M>(words: &RichText) -> Element<M> {
    let mut element = input(words.text()).multiline().spans(words.spans());
    if let Kind::Input(content) = &mut element.kind {
        content.rich = true;
    }
    element
}

/// A drawing, at its own size unless it's given another.
pub fn svg<M>(svg: Arc<Svg>) -> Element<M> {
    Element::from_kind(Kind::Image(ImageSource::Svg(svg)))
}

/// A picture the host was given by this id.
pub fn image<M>(id: ImageId, size: Size) -> Element<M> {
    Element::from_kind(Kind::Image(ImageSource::Texture { id, size }))
}

/// Room for something the application draws there itself on the GPU.
pub fn viewport<M>(id: ImageId) -> Element<M> {
    image(id, Size::ZERO).size(Length::Fill(1.0), Length::Fill(1.0))
}

/// Room for a view of the system's own, such as a web page, a map or what a camera sees. The application's Swift and Kotlin
/// make it, under this name, and are told of `given` each time that changes. It's over what's behind this element and under
/// what's in front, and is there for as long as the element is. Its children are shown in its place where there's no such
/// view, as on a desk and in a test.
pub fn native<M>(name: impl Into<Arc<str>>, given: impl Into<Data>) -> Element<M> {
    let mut element = stack().size(Length::Fill(1.0), Length::Fill(1.0));
    element.native = Some(Arc::new(Native { name: name.into(), given: given.into() }));
    element
}

/// A picture the application draws into itself.
pub fn canvas<M>(canvas: &Canvas) -> Element<M> {
    Element::from_kind(Kind::Image(ImageSource::Canvas { canvas: canvas.clone(), revision: canvas.revision() }))
}

/// `paint` can't capture anything, so whatever the picture shows must come through `deps`.
#[track_caller]
pub fn painted<M, Deps: PartialEq + Send + Sync + 'static>(deps: Deps, paint: fn(&mut Painter, &Deps)) -> Element<M> {
    canvas(&Canvas::painted(deps, paint))
}

/// Lines and curves, placed from this element's corner and drawn wherever they go, even past its edges. They cost far less
/// than `painted` when they change or move, and are sharp however large they're shown. Where one that can be seen through
/// turns sharply, it covers itself: give the element an `opacity` instead of the colour.
pub fn strokes<M>(all: impl IntoIterator<Item = Stroke>) -> Element<M> {
    Element::from_kind(Kind::Strokes(all.into_iter().collect()))
}

/// A picture the host loads from a path.
pub fn asset<M>(path: impl Into<Arc<str>>, size: Size) -> Element<M> {
    Element::from_kind(Kind::Image(ImageSource::Asset { path: path.into(), size }))
}

/// A picture from a path, repeated over whatever room it has.
pub fn tiled<M>(path: impl Into<Arc<str>>, tile: Size) -> Element<M> {
    Element::from_kind(Kind::Image(ImageSource::Tiled { path: path.into(), tile }))
}

/// Takes up the room left over, which pushes what's after it to the end.
pub fn spacer<M>() -> Element<M> {
    column().expand(1)
}

impl<M> Element<M> {
    pub fn from_kind(kind: Kind<M>) -> Element<M> {
        Element {
            kind,
            style: Style::default(),
            paint: Paint::default(),
            states: None,
            key: None,
            maker: NodeId::ROOT,
            children: Vec::new(),
            handlers: None,
            focusable: false,
            blocks_pointer: false,
            motion: None,
            transform: None,
            group: None,
            clips: false,
            cursor: None,
            semantics: None,
            hint: None,
            selectable: false,
            bare: false,
            sticks: false,
            culls: false,
            selection_group: false,
            selection_column: None,
            transition: None,
            focus_scope: false,
            autofocus: false,
            place: None,
            effect: None,
            entry: None,
            native: None,
            provides: Vec::new(),
        }
    }

    fn handlers_mut(&mut self) -> &mut Handlers<M> {
        self.handlers.get_or_insert_with(Default::default)
    }

    fn states_mut(&mut self) -> &mut StatePaint {
        self.states.get_or_insert_with(Default::default)
    }

    /// Focus, scrolling and what components remember follow a key wherever it moves, even into another component that's
    /// given it to show, and tests find elements by it. Give one to whatever repeats or moves, and use each once in the
    /// component that writes it, or in a list.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self.maker = maker();
        self
    }

    /// Another element, words, or an `Option` or `Vec` of elements. An absent one still holds its place.
    pub fn child(mut self, child: impl IntoChildren<M>) -> Self {
        if !matches!(self.kind, Kind::Text(_)) {
            child.add_to(&mut self.children);
            return self;
        }
        let mut added = Vec::new();
        child.add_to(&mut added);
        self.children(added)
    }

    /// Text takes them in among its words. Those that are only words themselves join it, and keep what's particular
    /// about how they look.
    pub fn children(mut self, children: impl IntoIterator<Item = Element<M>>) -> Self {
        let Kind::Text(content) = &mut self.kind else {
            self.children.extend(children);
            return self;
        };
        let mut words = content.text.to_string();
        let mut spans = content.spans.as_ref().map_or_else(Vec::new, |spans| spans.to_vec());
        for child in children {
            let start = words.len();
            if let Some(joining) = child.only_words() {
                words.push_str(&joining.text);
                spans.push(TextSpan::new(start..words.len(), child.words_style(joining)));
                let own = joining.spans.iter().flat_map(|spans| spans.iter());
                spans.extend(own.map(|TextSpan { part, style }| {
                    TextSpan::new(start + part.start..start + part.end, style.clone())
                }));
                continue;
            }
            if !matches!(child.kind, Kind::Hole) {
                words.push(HOLE);
                let room = TextStyle { room: Some(Size::ZERO), ..TextStyle::default() };
                spans.push(TextSpan::new(start..words.len(), room));
            }
            self.children.push(child);
        }
        content.text = words.into();
        content.spans = (!spans.is_empty()).then(|| spans.into());
        self
    }

    fn only_words(&self) -> Option<&TextContent> {
        let Kind::Text(content) = &self.kind else { return None };
        let plain = Paint { color: self.paint.color, ..Paint::default() };
        let only = self.paint == plain
            && content.align == TextAlign::Start
            && content.truncate == Truncate::None
            && content.features == Features::default()
            && self.children.is_empty()
            && self.key.is_none()
            && self.semantics.is_none()
            && self.is_bare_of_all_but_paint();
        only.then_some(content)
    }

    fn is_bare_of_all_but_paint(&self) -> bool {
        self.style == Style::default()
            && self.provides.is_empty()
            && !(self.focusable || self.blocks_pointer || self.clips || self.selectable || self.bare || self.sticks)
            && !(self.culls || self.selection_group || self.focus_scope || self.autofocus)
            && self.selection_column.is_none()
            && self.states.is_none()
            && self.handlers.is_none()
            && self.motion.is_none()
            && self.transform.is_none()
            && self.group.is_none()
            && self.cursor.is_none()
            && self.hint.is_none()
            && self.transition.is_none()
            && self.place.is_none()
            && self.effect.is_none()
            && self.entry.is_none()
            && self.native.is_none()
    }

    /// What was asked of a component from outside, for what it renders to have. None when that's only a name.
    pub(crate) fn asked(&self) -> Option<Arc<Element<M>>>
    where
        M: Clone,
    {
        if self.paint == Paint::default() && self.is_bare_of_all_but_paint() {
            return None;
        }
        let children = Vec::new();
        Some(Arc::new(Element { kind: Kind::Hole, key: None, semantics: None, children, ..self.clone() }))
    }

    /// As though the calls on `outer` had been made on this one, after its own.
    pub(crate) fn within(self, outer: &Element<M>, joins: &Joins<M>) -> Element<M>
    where
        M: Clone,
    {
        let outer = outer.clone();
        let handlers = match (outer.handlers, self.handlers) {
            (Some(outer), Some(inner)) => Some(Box::new(outer.over(&inner, joins))),
            (outer, inner) => outer.or(inner),
        };
        let states = match (outer.states, self.states) {
            (Some(outer), Some(inner)) => Some(Box::new(outer.over(&inner))),
            (outer, inner) => outer.or(inner),
        };
        Element {
            kind: self.kind,
            key: self.key,
            maker: self.maker,
            children: self.children,
            semantics: self.semantics,
            style: outer.style.over(&self.style),
            paint: outer.paint.over(&self.paint),
            states,
            handlers,
            focusable: outer.focusable || self.focusable,
            blocks_pointer: outer.blocks_pointer || self.blocks_pointer,
            motion: outer.motion.or(self.motion),
            transform: outer.transform.or(self.transform),
            group: outer.group.or(self.group),
            clips: outer.clips || self.clips,
            cursor: outer.cursor.or(self.cursor),
            hint: outer.hint.or(self.hint),
            selectable: outer.selectable || self.selectable,
            bare: outer.bare || self.bare,
            sticks: outer.sticks || self.sticks,
            culls: outer.culls || self.culls,
            selection_group: outer.selection_group || self.selection_group,
            selection_column: outer.selection_column.or(self.selection_column),
            transition: outer.transition.or(self.transition),
            focus_scope: outer.focus_scope || self.focus_scope,
            autofocus: outer.autofocus || self.autofocus,
            place: outer.place.or(self.place),
            effect: outer.effect.or(self.effect),
            entry: outer.entry.or(self.entry),
            native: outer.native.or(self.native),
            provides: outer.provides.into_iter().chain(self.provides).collect(),
        }
    }

    fn words_style(&self, content: &TextContent) -> TextStyle {
        let usual = TextContent::new("");
        TextStyle {
            color: self.paint.color,
            weight: Some(content.weight).filter(|weight| *weight != usual.weight),
            size: Some(content.size).filter(|size| *size != usual.size),
            font: content.font.clone(),
            ..TextStyle::default()
        }
    }

    pub(crate) fn link(part: ops::Range<usize>, words: &str, press: Action<M>) -> Element<M> {
        let lit = |paint: Paint| Paint { background: Some(LINK_LIT), radius: LINK_RADIUS, ..paint };
        let mut link = Element::from_kind(Kind::Part(part)).focusable(true).cursor(Cursor::Pointer).role(Role::Link);
        link.handlers_mut().press = Some(press);
        link.label(words.replace(HOLE, "").trim()).hovered(lit).focused(lit)
    }

    /// As big as what's in it unless this says otherwise. A number is pixels.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.style.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.style.height = height.into();
        self
    }

    pub fn size(self, width: impl Into<Length>, height: impl Into<Length>) -> Self {
        self.width(width).height(height)
    }

    pub fn min_width(mut self, width: impl Into<Length>) -> Self {
        self.style.min_width = Some(width.into());
        self
    }

    pub fn max_width(mut self, width: impl Into<Length>) -> Self {
        self.style.max_width = Some(width.into());
        self
    }

    pub fn min_height(mut self, height: impl Into<Length>) -> Self {
        self.style.min_height = Some(height.into());
        self
    }

    pub fn max_height(mut self, height: impl Into<Length>) -> Self {
        self.style.max_height = Some(height.into());
        self
    }

    /// Takes all the room its parent has.
    pub fn fill(self) -> Self {
        self.width(Length::Fill(1.0)).height(Length::Fill(1.0))
    }

    /// Changes it only if something's so, without breaking off to an `if`.
    pub fn when(self, so: bool, change: impl FnOnce(Self) -> Self) -> Self {
        if so { change(self) } else { self }
    }

    /// Its share of the room left over along its parent's line.
    pub fn expand(mut self, weight: impl Number) -> Self {
        self.style.expand = weight.to_f32();
        self
    }

    /// Its share of what has to be given up along its parent's line when there's too little room. None keeps it whole.
    pub fn shrink(mut self, weight: impl Number) -> Self {
        self.style.shrink = weight.to_f32();
        self
    }

    /// The same all round from one number, or across and then down from two.
    pub fn padding(mut self, padding: impl Into<Insets>) -> Self {
        self.style.padding = padding.into();
        self
    }

    /// Room inside its edges, on every side.
    pub fn pad(self, amount: impl Number) -> Self {
        self.padding(Insets::all(amount.to_f32()))
    }

    /// Room inside its edges: at the left and right, then at the top and bottom.
    pub fn pad_xy(self, horizontal: impl Number, vertical: impl Number) -> Self {
        self.padding(Insets::symmetric(horizontal.to_f32(), vertical.to_f32()))
    }

    /// Room around the outside.
    pub fn margin(mut self, margin: impl Into<Insets>) -> Self {
        self.style.margin = margin.into();
        self
    }

    /// Room between each child and the next.
    pub fn gap(mut self, gap: impl Number) -> Self {
        self.style.gap = gap.to_f32();
        self
    }

    /// Where what's inside goes along the line, when there's room to spare.
    pub fn justify(mut self, justify: Justify) -> Self {
        self.style.justify = justify;
        self
    }

    /// Where what's inside goes across the line: up and down in a `row`, and side to side in a `column`. It stretches unless
    /// told otherwise.
    pub fn align(mut self, align: Align) -> Self {
        self.style.align = align;
        self
    }

    /// Where this one goes in what holds it, side to side, whatever that says of the rest.
    pub fn align_x(mut self, align: Align) -> Self {
        self.style.align_x = Some(align);
        self
    }

    /// Where this one goes in what holds it, up and down, whatever that says of the rest.
    pub fn align_y(mut self, align: Align) -> Self {
        self.style.align_y = Some(align);
        self
    }

    /// Puts this in the middle of its parent, both ways, as far as the parent leaves room. `center_content` is for what's
    /// inside this.
    pub fn center_self(self) -> Self {
        self.align_x(Align::Center).align_y(Align::Center)
    }

    /// Puts what's inside this in its middle, both ways. `center_self` is for this one in its parent.
    pub fn center_content(self) -> Self {
        self.align(Align::Center).justify(Justify::Center)
    }

    /// Takes it out of the line, to be placed against the whole box of its parent, over the padding: at the top left, unless
    /// `align_x` and `align_y` say otherwise, and moved from there by its margins.
    pub fn absolute(mut self) -> Self {
        self.style.absolute = true;
        self
    }

    /// Leaves it out of the interface and keeps the state of all that's in it, as for a tab behind another. For anything but
    /// a row of a list.
    pub fn put_away(mut self, away: bool) -> Self {
        self.style.put_away = away;
        self
    }

    /// A click, a tap, Enter, Space, or a controller's button. It takes the focus and says it's a button, unless told
    /// otherwise.
    pub fn on_press<Marker>(mut self, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().press = Some(action.into_action());
        self.focusable = true;
        self
    }

    /// An arrow or a controller's, while this or something in it has the focus. The nearest is asked first, and one that gives
    /// `None` leaves it to the next. With nothing from any, the focus moves.
    pub fn on_nav<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        nav: impl Fn(Direction) -> Option<Done> + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().nav = Some(Arc::new(move |direction| nav(direction).map(IntoAction::into_action)));
        self
    }

    /// What's typed while it has the focus, for an element that isn't a field.
    pub fn on_text<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        text: impl Fn(&str) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().text = Some(Arc::new(move |typed| text(typed).into_action()));
        self.focusable = true;
        self
    }

    /// Returning `None` leaves the key for what's around this.
    pub fn on_key<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        key: impl Fn(Key) -> Option<Done> + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().key = Some(Arc::new(move |pressed| key(pressed).map(IntoAction::into_action)));
        self
    }

    /// Takes every key while it has the focus, Tab and Escape too, for choosing a shortcut. Nothing else hears them.
    pub fn on_shortcut<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        told: impl Fn(Shortcut) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().shortcut = Some(Arc::new(move |pressed| told(pressed).into_action()));
        self.focusable = true;
        self
    }

    /// Told of every key pressed while the focus is within it, or nowhere, and of the command it ran. The key still does
    /// what it does.
    pub fn on_keys<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        told: impl Fn(&SeenKey) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().keys = Some(Arc::new(move |seen| told(seen).into_action()));
        self
    }

    pub fn plugin(mut self, plugin: Plugin) -> Self {
        self.handlers_mut().plugins.push(plugin);
        self
    }

    /// Escape, or a controller's button for going back, from anywhere inside it.
    pub fn on_back<Marker>(mut self, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().back = Some(action.into_action());
        self
    }

    /// True as a mouse comes over it or anything inside it, and false as it leaves.
    pub fn on_hover<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        change: impl Fn(bool) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().hover = Some(Arc::new(move |over| change(over).into_action()));
        self
    }

    /// As `on_focus`, but only for this itself, and not for what's in it.
    pub fn on_own_focus<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        focus: impl Fn(bool) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().own_focus = Some(Arc::new(move |has| focus(has).into_action()));
        self
    }

    /// True as the focus comes to it or anything inside it, and false as it leaves.
    pub fn on_focus<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        change: impl Fn(bool) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().focus = Some(Arc::new(move |focused| change(focused).into_action()));
        self
    }

    /// Takes files let go of over it from another application, and says where on it that was. `on_item_drop` is for what's dragged within the window.
    pub fn on_drop<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        receive: impl Fn(&[File], &FilesOver) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().drop = Some(Arc::new(move |files, over| receive(files, over).into_action()));
        self
    }

    /// Told as files from another application are dragged over it, and with None once they have gone or been dropped. For
    /// showing that it takes them, and where they would land.
    pub fn on_files_over<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        follow: impl Fn(Option<&FilesOver>) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().files_over = Some(Arc::new(move |over| follow(over).into_action()));
        self
    }

    /// Follows a pointer from its press here until it's let go of, wherever it goes meanwhile. For dragging.
    pub fn on_pointer<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        follow: impl Fn(&PointerEvent) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().pointer = Some(Arc::new(move |event| follow(event).into_action()));
        self
    }

    /// The pointer moving over it with nothing held down. A finger does so by resting on it first, then sliding.
    pub fn on_move<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        track: impl Fn(&PointerEvent) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().track = Some(Arc::new(move |event| track(event).into_action()));
        self
    }

    /// A press with a button other than the main one, followed as `on_pointer` follows that until it's let go. For the
    /// secondary one, this takes the place of a menu.
    pub fn on_button<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        button: PointerButton,
        follow: impl Fn(&PointerEvent) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().buttons.push((button, Arc::new(move |event| follow(event).into_action())));
        self
    }

    /// The second press of two in quick succession. `on_press` hears both. Give an `action` too, as this is hard to find
    /// and can't be done from a keyboard.
    pub fn on_double_press<Marker>(mut self, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().double = Some(action.into_action());
        self
    }

    /// Each key as it goes down and as it comes up, while the focus is within this or nowhere. It's for holding keys, as
    /// a game does. `on_key`, `on_text` and `shortcut` are for what keys do, and still hear them.
    pub fn on_key_change<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        told: impl Fn(&KeyChange) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().key_change = Some(Arc::new(move |change| told(change).into_action()));
        self
    }

    /// Files to be dragged from here to another application. Asked for as a drag begins. On macOS and Windows.
    pub fn drag_files(mut self, files: impl Fn() -> Vec<File> + Send + Sync + 'static) -> Self {
        self.handlers_mut().carry = Some(Arc::new(files));
        self
    }

    /// Lets this be dragged to anything in the window with `on_item_drop`, which is told of `item`. A mouse takes it at
    /// once, and a finger after resting on it. Escape puts it back. Give another way to do the same, as this can't be
    /// done from a keyboard.
    pub fn drag_item(mut self, item: impl Into<Arc<str>>) -> Self {
        self.handlers_mut().item = Some(item.into());
        self
    }

    /// For selecting cells of a grid or rows of a list: hears a press on one, each that it's dragged to, and its end. Held
    /// past an edge, it scrolls on. Where there are no cells it's told of the nearest, and `inside` is false. Do nothing for the press to have no more of it. A finger is only heard as it taps. A
    /// field in a cell keeps its own presses, and so does a button.
    pub fn on_cells<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        told: impl Fn(&CellEvent) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().cells = Some(Arc::new(move |event| told(event).into_action()));
        self
    }

    /// Told true as this is picked up to be dragged, before anything is told it's over it, and false once it's let go of
    /// or put back, before anything is told it was dropped there. For showing what would take it only meanwhile.
    pub fn on_item_lifted<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        follow: impl Fn(bool) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().item_lifted = Some(Arc::new(move |lifted: &bool| follow(*lifted).into_action()));
        self
    }

    /// Told where this was let go of, after whatever took it, and not when Escape puts it back. For taking something away
    /// by dragging it out. It flies back to its place unless something took it or this returns something.
    pub fn on_item_let_go<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        told: impl Fn(&ItemEnd) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().item_let_go = Some(Arc::new(move |end: &ItemEnd| told(end).into_action()));
        self
    }

    /// Told as an item is dragged over this, and with None once it has gone or been dropped. For showing where it would
    /// land.
    pub fn on_item_over<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        follow: impl Fn(Option<&ItemOver>) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().item_over = Some(Arc::new(move |over| follow(over).into_action()));
        self
    }

    /// Takes items dragged with `drag_item`. The nearest around the pointer that has this does, and it can be the item
    /// itself.
    pub fn on_item_drop<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        receive: impl Fn(&ItemOver) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().item_drop = Some(Arc::new(move |over| receive(over).into_action()));
        self
    }

    /// For zooming: two fingers on a screen or a Mac's trackpad, or a wheel turned with Control held.
    pub fn on_pinch<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        follow: impl Fn(&Pinch) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().pinch = Some(Arc::new(move |pinch| follow(pinch).into_action()));
        self
    }

    /// A finger or a mouse dragged that way from anywhere in this. A finger scrolls instead wherever something nearer to
    /// it still can that way, and a mouse selects text instead. Give another way to do the same, as this is hard to find
    /// and can't be done from a keyboard.
    pub fn on_swipe<Marker, Done: IntoAction<M, Marker>>(
        self,
        way: SwipeWay,
        follow: impl Fn(&Swipe) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.swiper(way, None, Arc::new(move |swipe| follow(swipe).into_action()))
    }

    /// Dragged inwards from an edge of this, beginning within `reach` of it. What's there can still be pressed.
    pub fn on_edge_swipe<Marker, Done: IntoAction<M, Marker>>(
        self,
        edge: Edge,
        reach: impl Number,
        follow: impl Fn(&Swipe) -> Done + Send + Sync + 'static,
    ) -> Self {
        let way = match edge {
            Edge::Left => SwipeWay::Right,
            Edge::Right => SwipeWay::Left,
            Edge::Top => SwipeWay::Down,
            Edge::Bottom => SwipeWay::Up,
        };
        self.swiper(way, Some((edge, reach.to_f32())), Arc::new(move |swipe| follow(swipe).into_action()))
    }

    fn swiper(mut self, way: SwipeWay, from: Option<(Edge, f32)>, follow: Swiped<M>) -> Self {
        self.handlers_mut().swipes.push(Swiper { way, from, follow });
        self
    }

    /// Each time its `.motion(..)` comes to rest.
    pub fn on_rest<Marker>(mut self, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().rest = Some(action.into_action());
        self
    }

    /// The wheel, or two fingers on a trackpad, in place of scrolling what it's in. Returning `None` leaves it to scroll
    /// as it would have. A region inside this keeps the ways that it scrolls itself, and this hears of the rest.
    pub fn on_scroll<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        scroll: impl Fn(&ScrollEvent) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().scroll = Some(Arc::new(move |event| scroll(event).into_action()));
        self
    }

    /// Works wherever the focus is, for as long as this is on screen. A `command` with one can go in menus too, and be
    /// changed.
    pub fn shortcut<Marker>(mut self, shortcut: impl Into<Shortcut>, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().shortcuts.push((shortcut.into(), action.into_action()));
        self
    }

    /// Told what a field's text would become. Nothing changes until the next `input(value)` says so.
    pub fn on_change<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        change: impl Fn(&str) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().change = Some(Arc::new(move |text| change(text).into_action()));
        self
    }

    /// The same, given text of its own, so a message that holds some will do: `.on_input(Msg::Renamed)`.
    pub fn on_input<Marker, Done: IntoAction<M, Marker>>(
        self,
        change: impl Fn(String) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.on_change(move |text| change(text.to_owned()))
    }

    /// Has the links in this text pressed, by pointer or keyboard. It's told where the one pressed goes.
    pub fn on_link<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        follow: impl Fn(&str) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().link = Some(Arc::new(move |to| follow(to).into_action()));
        self
    }

    /// Told what each edit to a field does, before `on_change` or `on_rich_change` has the whole text: which bytes go, what
    /// replaces them, and where the cursors are after. `Edits::carried` has a place in the text follow along. A change of
    /// looks alone isn't an edit.
    pub fn on_edit<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        edited: impl Fn(&Edits) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().edited = Some(Arc::new(move |edits| edited(edits).into_action()));
        self
    }

    /// Told what a `rich_input` would become, styles and all, after each edit.
    pub fn on_rich_change<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        change: impl Fn(&RichText) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().rich = Some(Arc::new(move |words| change(words).into_action()));
        self
    }

    /// Told where the cursor of a field is whenever that changes while it has the focus.
    pub fn on_selection<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        selected: impl Fn(&Selected) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().selected = Some(Arc::new(move |now| selected(now).into_action()));
        self
    }

    /// Makes this somewhere to type, for an editor of your own.
    pub fn text_entry(mut self, entry: TextEntry) -> Self {
        self.entry = Some(Box::new(entry));
        self.focusable = true;
        self
    }

    /// Told what an input method is composing in a `text_entry`, which goes at the caret until it's typed or empty.
    pub fn on_compose<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        compose: impl Fn(&str) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().compose = Some(Arc::new(move |text| compose(text).into_action()));
        self
    }

    /// Told what's pasted while it has the focus. It's for an element of your own, as a field pastes by itself.
    pub fn on_paste<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        paste: impl Fn(&str) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().paste = Some(Arc::new(move |text| paste(text).into_action()));
        self
    }

    /// Told what a phone's keyboard, or a screen reader, changed in a `text_entry`. Without it `on_text` hears what's
    /// typed at the caret and nothing else can be changed.
    pub fn on_replace<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        replaced: impl Fn(&Replaced) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().replaced = Some(Arc::new(move |what| replaced(what).into_action()));
        self
    }

    /// Has Enter do what `on_submit` says in a field of several lines, as for a message, where Shift and Enter still start
    /// a line. Otherwise it takes Command or Control as well.
    pub fn enter_submits(mut self) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.enter_submits = true;
        }
        self
    }

    /// Enter in a field. In one of several lines, that's with Command or Control held, unless it `enter_submits`.
    pub fn on_submit<Marker>(mut self, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().submit = Some(action.into_action());
        self
    }

    /// A field's own colour made fainter, unless this says otherwise.
    pub fn placeholder_color(mut self, color: Color) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.placeholder_color = Some(color);
        }
        self
    }

    /// Shows while a field is empty. Give it a `label` too, as this isn't one.
    pub fn placeholder(mut self, words: impl Into<Arc<str>>) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.placeholder = Some(words.into());
        }
        self
    }

    pub fn multiline(mut self) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.multiline = true;
        }
        self
    }

    /// Types as a code editor does: Tab moves lines in and Shift and Tab out, a new line starts where the last did, and
    /// Command or Control and `/` make lines comments. Escape first lets Tab move the focus. Lines don't wrap, so it's
    /// as large as its text unless told otherwise, and goes in something that scrolls.
    pub fn code(mut self, code: Code) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            (content.code, content.multiline) = (Some(code), true);
        }
        self
    }

    /// Fields with the same name here can be typed in together: selecting the next match goes on into the others, and
    /// Alt and a press puts a cursor in them. Each still hears only its own change. Passwords never join in.
    pub fn cursor_group(mut self, name: impl Into<Arc<str>>) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.group = Some(name.into());
        }
        self
    }

    /// Shows dots, keeps the text off the clipboard, and keeps it from AI clients.
    pub fn password(mut self) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.masked = true;
        }
        self
    }

    /// For an address, a name to sign in with or a code: a phone's keyboard doesn't correct it, begin it with a capital or
    /// learn it. A `password` is so already, but not once it's shown.
    pub fn verbatim(mut self) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.verbatim = true;
        }
        self
    }

    /// Which keyboard a phone opens for it. Any but `Keyboard::Words` makes it `verbatim`. It's only what's offered: check
    /// what comes, as anything can be pasted.
    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        if let Kind::Input(content) = &mut self.kind {
            content.keyboard = keyboard;
        }
        self
    }

    /// Words that show beside it once the pointer has rested on it, or while it has the focus.
    pub fn hint(mut self, words: impl Into<Arc<str>>) -> Self {
        self.hint = Some(words.into());
        self
    }

    fn semantics_mut(&mut self) -> &mut Semantics {
        self.semantics.get_or_insert_with(Default::default)
    }

    pub fn role(mut self, role: Role) -> Self {
        self.semantics_mut().role = Some(role);
        self
    }

    /// What a screen reader calls it. Without one it's called by the words inside it.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.semantics_mut().label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.semantics_mut().checked = Some(checked);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.semantics_mut().selected = Some(selected);
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.semantics_mut().expanded = Some(expanded);
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.semantics_mut().value = Some(value);
        self
    }

    /// What its value is called, where a number alone wouldn't say.
    pub fn value_text(mut self, words: impl Into<String>) -> Self {
        self.semantics_mut().value_text = Some(words.into());
        self
    }

    pub fn range(mut self, min: impl Number, max: impl Number, step: impl Number) -> Self {
        self.semantics_mut().range = Some(Range { min: min.to_f32(), max: max.to_f32(), step: step.to_f32() });
        self
    }

    /// The end of what `on_pointer` follows, wherever the pointer is by then, or right after `on_nav` or `on_set_value`
    /// changes something at once. One step of undo goes from one of these to the next. Something around several controls
    /// hears it of all of them, as around a `color_picker` or a panel of sliders.
    pub fn on_let_go<Marker>(mut self, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().let_go = Some(action.into_action());
        self
    }

    /// For a screen reader or an AI client setting the value outright.
    pub fn on_set_value<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        set: impl Fn(f32) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().adjust = Some(Arc::new(move |value| set(value).into_action()));
        self
    }

    /// Something else that can be done to it, for screen readers and AI clients. It doesn't show.
    pub fn action<Marker>(
        mut self,
        name: impl Into<Arc<str>>,
        description: impl Into<Arc<str>>,
        action: impl IntoAction<M, Marker>,
    ) -> Self {
        let action = NamedAction { name: name.into(), description: description.into(), action: action.into_action() };
        self.handlers_mut().actions.push(action);
        self
    }

    /// Hears what the view of a `native` says with this name.
    pub fn on_told<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        name: impl Into<Arc<str>>,
        told: impl Fn(&Data) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().told.push((name.into(), Arc::new(move |data| told(data).into_action())));
        self
    }

    /// Offers a command while this is on screen: to menus, shortcuts, a palette and AI clients.
    pub fn command(mut self, command: Command<M>) -> Self {
        self.handlers_mut().commands.push(command);
        self
    }

    pub fn description(mut self, words: impl Into<String>) -> Self {
        self.semantics_mut().description = Some(words.into());
        self
    }

    /// Turns off everything in it, and fades it.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.semantics_mut().disabled = disabled;
        self
    }

    /// Has a screen reader say what's in it whenever that changes.
    pub fn live(mut self, live: Live) -> Self {
        self.semantics_mut().live = Some(live);
        self
    }

    pub fn level(mut self, level: usize) -> Self {
        self.semantics_mut().level = Some(level);
        self
    }

    /// Which it is of how many, counted from 1, where not all of them are in the tree.
    pub fn position(mut self, position: usize, of: usize) -> Self {
        self.semantics_mut().position = Some((position, of));
        self
    }

    /// Keeps what's inside from connected programs and their pictures. Screen readers still read it.
    pub fn private(mut self) -> Self {
        self.semantics_mut().private = true;
        self
    }

    /// Has a connected program ask a person before using this or anything in it.
    pub fn needs_confirmation(mut self) -> Self {
        self.semantics_mut().confirm = true;
        self
    }

    /// Keeps where it is in `place`, for a handler to read.
    pub fn place_in(mut self, place: &Place) -> Self {
        self.place = Some(place.clone());
        self
    }

    /// Runs a shader over it and what's in it.
    pub fn effect(mut self, effect: Effect) -> Self {
        self.effect = Some(Shading::Still(Box::new(effect)));
        self
    }

    pub fn effect_by(mut self, effect: impl Fn(&MotionInput) -> Effect + Send + Sync + 'static) -> Self {
        self.effect = Some(Shading::By(Arc::new(effect)));
        self
    }

    /// Keeps it and all that's in it from screen readers, for a picture that says nothing the words don't, or a page that's
    /// out of sight.
    pub fn decorative(mut self) -> Self {
        self.semantics_mut().hidden = true;
        self
    }

    /// Has the `selectable` texts in this selected and copied as one, as in a chat, a log or a table. What's side by side is
    /// copied with a tab between, and the rest with a new line. Rows of a list that haven't been built are for copying.
    pub fn selection_group(mut self) -> Self {
        self.selection_group = true;
        self
    }

    /// Which column of a `selection_group` this and what's in it are. What's selected from one stays in it, as for one side
    /// of a comparison.
    pub fn selection_column(mut self, column: usize) -> Self {
        self.selection_column = Some(column);
        self
    }

    /// Leaves children far outside the view out of layout until they're scrolled near. They keep their state.
    pub fn cull(mut self) -> Self {
        self.culls = true;
        self
    }

    /// Starts at the end and stays there as more is added, as for a chat or a log, unless it's been scrolled away from it.
    pub fn sticks_to_end(mut self) -> Self {
        self.sticks = true;
        self
    }

    pub fn scrollbars(mut self, shown: bool) -> Self {
        self.bare = !shown;
        self
    }

    /// Eases its colours, borders and corners for this many seconds whenever they change.
    pub fn transition(mut self, seconds: impl Number) -> Self {
        self.transition = Some(seconds.to_f32());
        self
    }

    /// Lifts it over everything, beside its parent or at a point, and out of the layout.
    pub fn float(mut self, float: Float) -> Self {
        self.style.float = Some(float);
        self
    }

    /// A press anywhere outside it, or `on_back`. For closing what floats.
    pub fn on_dismiss<Marker>(mut self, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().dismiss = Some(action.into_action());
        self
    }

    /// A right click, a finger held still, or a keyboard's or controller's menu button, with where the menu goes. Shift and
    /// F10 is a keyboard's too, unless something has it. A finger opens one as it lifts where it could also be dragging, and
    /// not at all where `on_pointer` follows it.
    pub fn on_context<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        open: impl Fn(Point) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().context = Some(Arc::new(move |at| open(at).into_action()));
        self
    }

    /// Takes the focus as it appears, keeps it inside, and gives it back as it goes. For dialogs and menus.
    pub fn focus_scope(mut self) -> Self {
        self.focus_scope = true;
        self
    }

    /// Takes the focus as it appears, or as the dialog or menu around it opens.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = Some(cursor);
        self
    }

    /// Done once, `delay` seconds after this first shows.
    pub fn on_appear<Marker>(mut self, delay: impl Number, action: impl IntoAction<M, Marker>) -> Self {
        self.handlers_mut().appear = Some((delay.to_f32(), action.into_action()));
        self
    }

    /// Told where this is laid out in the window, once it's first shown and whenever that changes. What's then shown
    /// differently is drawn a frame later. `Ui::rect_of` is for asking.
    pub fn on_layout<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        placed: impl Fn(Rect) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().placed = Some(Arc::new(move |at| placed(at).into_action()));
        self
    }

    /// Told how far something that scrolls has been scrolled and how far it can be, once it's first shown and whenever either
    /// changes, however it came about. A `grid` tells of each way apart. For a mark beside a list, or getting more as its end
    /// comes near.
    pub fn on_scrolled<Marker, Done: IntoAction<M, Marker>>(
        mut self,
        scrolled: impl Fn(&ScrollInfo) -> Done + Send + Sync + 'static,
    ) -> Self {
        self.handlers_mut().scrolled = Some(Arc::new(move |info| scrolled(info).into_action()));
        self
    }

    /// What can be pressed or typed in can have the focus already.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Whether it can have the focus itself. What a component makes isn't known yet, so that's false.
    pub fn is_focusable(&self) -> bool {
        self.focusable
    }

    /// Keeps the pointer from what's behind it, though it does nothing itself.
    pub fn blocks_pointer(mut self, blocks: bool) -> Self {
        self.blocks_pointer = blocks;
        self
    }

    /// Moves, sizes or turns it by the time, on every frame until it returns a `.settled()` pose. Nothing else is laid out
    /// again for it.
    pub fn motion<Moved: Into<Pose>>(mut self, motion: impl Fn(&MotionInput) -> Moved + Send + Sync + 'static) -> Self {
        self.motion = Some(Arc::new(move |input| motion(input).into()));
        self
    }

    /// Moves, sizes or turns it and everything in it, without changing where anything else is.
    pub fn transform(mut self, transform: Transform) -> Self {
        self.transform = Some(transform);
        self
    }

    /// Fades it and everything in it as one thing, so that what's behind doesn't show through what's in front.
    pub fn opacity(mut self, opacity: impl Number) -> Self {
        self.paint.opacity = opacity.to_f32();
        self
    }

    pub fn blend(mut self, blend: Blend) -> Self {
        self.paint.blend = blend;
        self
    }

    /// Blurs what's behind it, as frosted glass does. It shows through a background that's partly clear.
    pub fn backdrop_blur(mut self, blur: impl Number) -> Self {
        self.paint.backdrop_blur = blur.to_f32();
        self
    }

    /// Blurs the desktop and the windows behind this one, in the element's own shape and wherever it moves. It shows
    /// through a `transparent` window that's drawn on the GPU, on a Mac. Elsewhere there's only the element's background,
    /// so give it one that does alone.
    pub fn desktop_blur(mut self, material: Material) -> Self {
        self.paint.desktop_blur = Some(material);
        self
    }

    /// Cuts what's in it to its own shape, rounded corners and all.
    pub fn clip(mut self) -> Self {
        self.clips = true;
        self
    }

    /// Hands a value to every component inside it, which reads it with `cx.context::<T>()`.
    pub fn provide<T: PartialEq + Send + Sync + 'static>(mut self, value: T) -> Self {
        self.provides.push(Provided::new(value));
        self
    }

    /// Holds the first rows and columns of a `grid` in place as the rest scrolls.
    pub fn pin(mut self, rows: usize, columns: usize) -> Self {
        if let Kind::Grid { pinned_rows, pinned_columns, .. } = &mut self.kind {
            (*pinned_rows, *pinned_columns) = (rows, columns);
        }
        self
    }

    /// The first rows of a `grid` are headings: they stay put, and `scroll_to_row` and `scroll_to_cell` count from the one
    /// after them, as `on_cells` does, which isn't told of these. The function that makes cells still counts them.
    pub fn headings(mut self, count: usize) -> Self {
        if let Kind::Grid { pinned_rows, headings, .. } = &mut self.kind {
            (*pinned_rows, *headings) = (count, count);
        }
        self
    }

    /// How the arrows and a controller move the focus among what's in it.
    pub fn group(mut self, group: Group) -> Self {
        self.group = Some(group);
        self
    }

    /// Its width over its height, for working out one from the other.
    pub fn aspect(mut self, ratio: impl Number) -> Self {
        self.style.aspect = Some(ratio.to_f32());
        self
    }

    pub fn box_shadow(mut self, color: Color, offset: Point) -> Self {
        self.paint.box_shadow = Some(Shadow::hard(color, offset));
        self
    }

    pub fn soft_shadow(mut self, color: Color, offset: Point, blur: impl Number) -> Self {
        self.paint.box_shadow = Some(Shadow { color, offset, blur: blur.to_f32() });
        self
    }

    fn text_mut(&mut self) -> Option<&mut TextContent> {
        match &mut self.kind {
            Kind::Text(content) => Some(content),
            Kind::Input(content) => Some(&mut content.text),
            _ => None,
        }
    }

    pub fn font_size(mut self, font_size: impl Number) -> Self {
        if let Some(content) = self.text_mut() {
            content.size = font_size.to_f32();
        }
        self
    }

    /// How far it is from one line to the next, as so many times the size of the letters. It's 1.2 unless set. A text of
    /// one line is as tall as ever.
    pub fn line_height(mut self, times: impl Number) -> Self {
        if let Some(content) = self.text_mut() {
            content.line_height = Some(times.to_f32());
        }
        self
    }

    /// Room between each paragraph and the next. A line break starts another paragraph.
    pub fn paragraph_space(mut self, space: impl Number) -> Self {
        if let Some(content) = self.text_mut() {
            content.paragraph_space = space.to_f32();
        }
        self
    }

    /// A family by name. The next that has the letters is used where it hasn't.
    pub fn font(mut self, family: impl Into<Arc<str>>) -> Self {
        if let Some(content) = self.text_mut() {
            content.font = Some(family.into());
        }
        self
    }

    /// From 100 to 900. Plain is 400, and bold 700.
    pub fn weight(mut self, weight: u16) -> Self {
        if let Some(content) = self.text_mut() {
            content.weight = weight;
        }
        self
    }

    /// Has parts of the text look different from the rest, by the bytes they're at. `rich` keeps the two together.
    pub fn spans(mut self, spans: impl Into<Spans>) -> Self {
        if let Some(content) = self.text_mut() {
            content.spans = Some(spans.into());
        }
        self
    }

    /// Lets text be selected and copied.
    pub fn selectable(mut self) -> Self {
        self.selectable = matches!(self.kind, Kind::Text(_));
        self
    }

    /// Keeps text to one line, with an ellipsis where it's cut.
    pub fn truncate(mut self) -> Self {
        if let Kind::Text(content) = &mut self.kind {
            content.truncate = Truncate::End;
        }
        self
    }

    pub fn truncate_middle(mut self) -> Self {
        if let Kind::Text(content) = &mut self.kind {
            content.truncate = Truncate::Middle;
        }
        self
    }

    /// Keeps text to one line, cut off at the edge where there's no room for it.
    pub fn no_wrap(mut self) -> Self {
        if let Kind::Text(content) = &mut self.kind {
            content.truncate = Truncate::Clip;
            self.clips = true;
        }
        self
    }

    /// Has every digit take as much room, in a font that can, so that numbers line up and stay still as they change.
    pub fn even_digits(self) -> Self {
        self.font_feature(*b"tnum", 1)
    }

    /// Turns on something a font can do, or with 0 turns it off: `*b"liga"` for the joining of letters, or `*b"zero"` for
    /// a slash through zero. One that can't carries on as it was.
    pub fn font_feature(mut self, name: [u8; 4], value: u32) -> Self {
        if let Some(content) = self.text_mut() {
            content.features = content.features.with(name, value);
        }
        self
    }

    pub fn text_align(mut self, align: TextAlign) -> Self {
        if let Some(content) = self.text_mut() {
            content.align = align;
        }
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.paint.background = Some(color);
        self
    }

    pub fn radius(mut self, radius: impl Number) -> Self {
        self.paint.radius = radius.to_f32();
        self
    }

    pub fn corners(mut self, corners: Corners) -> Self {
        self.paint.corners = Some(corners);
        self
    }

    /// `angle` is in radians: at 0 it goes from left to right, and at a quarter turn from the top down.
    pub fn gradient(mut self, from: Color, to: Color, angle: f32) -> Self {
        self.paint.gradient = Some(Gradient { from, to, angle });
        self
    }

    pub fn border(mut self, width: impl Number, color: Color) -> Self {
        self.paint.border = Some(Border { width: width.to_f32(), colors: Sides::all(color) });
        self
    }

    /// A line around the outside that takes no room and is drawn over what's inside, unlike a border.
    pub fn outline(mut self, width: impl Number, color: Color) -> Self {
        self.paint = self.paint.outline(width, color);
        self
    }

    /// How far off its edges the outline is. Less than nothing is inside them.
    pub fn outline_gap(mut self, gap: impl Number) -> Self {
        let outline = self.paint.outline.unwrap_or(Outline { width: 0.0, gap: 0.0, color: Color::TRANSPARENT });
        self.paint.outline = Some(Outline { gap: gap.to_f32(), ..outline });
        self
    }

    pub fn bevel(mut self, width: impl Number, light: Color, shade: Color) -> Self {
        let colors = Sides { top: light, left: light, bottom: shade, right: shade };
        self.paint.border = Some(Border { width: width.to_f32(), colors });
        self
    }

    /// Of its words, and of any inside it that have none of their own.
    pub fn color(mut self, color: Color) -> Self {
        self.paint.color = Some(color);
        self
    }

    pub fn shadow(mut self, color: Color, offset: Point) -> Self {
        self.paint.shadow = Some(Shadow::hard(color, offset));
        self
    }

    pub fn paint(mut self, paint: Paint) -> Self {
        self.paint = paint;
        self
    }

    /// How it looks while it has the focus, from how it looks otherwise.
    pub fn focused(mut self, change: impl FnOnce(Paint) -> Paint) -> Self {
        let look = Look::new(self.paint, change);
        self.states_mut().focused = Some(look);
        self
    }

    /// How it looks with the pointer over it, from how it looks otherwise.
    pub fn hovered(mut self, change: impl FnOnce(Paint) -> Paint) -> Self {
        let look = Look::new(self.paint, change);
        self.states_mut().hovered = Some(look);
        self
    }

    /// How it looks while disabled. Without this it's faded, with everything in it.
    pub fn disabled_look(mut self, change: impl FnOnce(Paint) -> Paint) -> Self {
        let look = Look::new(self.paint, change);
        self.states_mut().disabled = Some(look);
        self
    }

    /// What's behind selected text. Without this it's the text's own color, faint.
    pub fn selection_color(mut self, color: Color) -> Self {
        self.paint.selection = Some(color);
        self
    }

    /// How it looks while it's held down, from how it looks otherwise.
    pub fn pressed(mut self, change: impl FnOnce(Paint) -> Paint) -> Self {
        let look = Look::new(self.paint, change);
        self.states_mut().pressed = Some(look);
        self
    }

    pub fn vertical(mut self) -> Self {
        if let Kind::Line { axis } | Kind::Wrap { axis } | Kind::Scroll { axis } | Kind::List { axis, .. } =
            &mut self.kind
        {
            *axis = Axis::Vertical;
        }
        self
    }

    pub fn horizontal(mut self) -> Self {
        if let Kind::Line { axis } | Kind::Wrap { axis } | Kind::Scroll { axis } | Kind::List { axis, .. } =
            &mut self.kind
        {
            *axis = Axis::Horizontal;
        }
        self
    }
}

/// A handler that has its own hold of the mapping it uses.
macro_rules! carrying {
    ($map:ident, $kind:ty, $handler:expr) => {{
        let $map = $map.clone();
        Arc::new($handler) as $kind
    }};
}

impl<M: Clone + Send + Sync + 'static> Element<M> {
    /// Turns the messages from within into its parent's, as `Msg::Search` or `move |told| Msg::Panel(place, told)` does.
    pub fn map<N: Clone + Send + Sync + 'static>(self, map: impl Fn(M) -> N + Send + Sync + 'static) -> Element<N> {
        self.mapped(&Mapping::new(map))
    }

    pub(crate) fn mapped<N: Clone + Send + Sync + 'static>(self, map: &Mapping<M, N>) -> Element<N> {
        let kind = match self.kind {
            Kind::Line { axis } => Kind::Line { axis },
            Kind::Wrap { axis } => Kind::Wrap { axis },
            Kind::Stack => Kind::Stack,
            Kind::Tiles { min } => Kind::Tiles { min },
            Kind::Scroll { axis } => Kind::Scroll { axis },
            Kind::List { axis, count, extent, rows, build } => Kind::List {
                axis,
                count,
                extent,
                rows,
                build: carrying!(map, RowBuilder<N>, move |index| build(index).mapped(&map)),
            },
            Kind::Grid { rows, columns, pinned_rows, pinned_columns, headings, build } => Kind::Grid {
                rows,
                columns,
                pinned_rows,
                pinned_columns,
                headings,
                build: carrying!(map, CellBuilder<N>, move |row, column| build(row, column).mapped(&map)),
            },
            Kind::Text(content) => Kind::Text(content),
            Kind::Part(part) => Kind::Part(part),
            Kind::Input(content) => Kind::Input(content),
            Kind::Image(source) => Kind::Image(source),
            Kind::Strokes(strokes) => Kind::Strokes(strokes),
            Kind::Component(inner) => Kind::Component(Arc::new(Mapped { inner, map: map.clone() })),
            Kind::Hole => Kind::Hole,
        };
        let handlers = self.handlers.map(|handlers| {
            let Handlers {
                press,
                nav,
                let_go,
                text,
                key,
                back,
                appear,
                rest,
                placed,
                scrolled,
                hover,
                focus,
                own_focus,
                files_over,
                drop,
                pointer,
                track,
                buttons,
                double,
                key_change,
                carry,
                item,
                cells,
                item_lifted,
                item_let_go,
                item_over,
                item_drop,
                pinch,
                scroll,
                swipes,
                shortcuts,
                change,
                submit,
                dismiss,
                context,
                adjust,
                actions,
                commands,
                shortcut,
                keys,
                plugins,
                link,
                edited,
                rich,
                selected,
                compose,
                paste,
                replaced,
                told,
            } = *handlers;
            let toggled = |handler: Toggled<M>| carrying!(map, Toggled<N>, move |on| handler(on).mapped(&map));
            let followed = |follow: Followed<M>| {
                carrying!(map, Followed<N>, move |event: &PointerEvent| follow(event).mapped(&map))
            };
            Box::new(Handlers {
                press: press.map(|action| action.mapped(map)),
                let_go: let_go.map(|action| action.mapped(map)),
                nav: nav.map(|nav| {
                    carrying!(map, Steered<N>, move |direction| nav(direction).map(|action| action.mapped(&map)))
                }),
                text: text.map(|text| carrying!(map, Changed<N>, move |typed: &str| text(typed).mapped(&map))),
                key: key.map(|key| {
                    carrying!(map, Pressed<N>, move |pressed| key(pressed).map(|action| action.mapped(&map)))
                }),
                back: back.map(|action| action.mapped(map)),
                appear: appear.map(|(delay, action)| (delay, action.mapped(map))),
                rest: rest.map(|action| action.mapped(map)),
                scrolled: scrolled.map(|scrolled| {
                    carrying!(map, Told<ScrollInfo, N>, move |info: &ScrollInfo| scrolled(info).mapped(&map))
                }),
                placed: placed.map(|placed| {
                    carrying!(map, Placed<N>, move |at| placed(at).mapped(&map))
                }),
                hover: hover.map(toggled),
                focus: focus.map(toggled),
                own_focus: own_focus.map(toggled),
                files_over: files_over
.map(|told| carrying!(map, FilesMoved<N>, move |over: Option<&FilesOver>| told(over).mapped(&map))),
                drop: drop.map(|drop| carrying!(map, Received<N>, move |files: &[File], over: &FilesOver| drop(files, over).mapped(&map))),
                pointer: pointer.map(followed),
                track: track.map(followed),
                buttons: buttons.into_iter().map(|(button, follow)| (button, followed(follow))).collect(),
                double: double.map(|action| action.mapped(map)),
                key_change: key_change
                    .map(|told| carrying!(map, KeyChanged<N>, move |change: &KeyChange| told(change).mapped(&map))),
                carry,
                item,
                cells: cells
                    .map(|told| carrying!(map, Told<CellEvent, N>, move |over: &CellEvent| told(over).mapped(&map))),
                item_lifted: item_lifted
                    .map(|told| carrying!(map, Told<bool, N>, move |lifted: &bool| told(lifted).mapped(&map))),
                item_let_go: item_let_go
                    .map(|told| carrying!(map, Told<ItemEnd, N>, move |end: &ItemEnd| told(end).mapped(&map))),
                item_over: item_over
                    .map(|told| carrying!(map, ItemMoved<N>, move |over: Option<&ItemOver>| told(over).mapped(&map))),
                item_drop: item_drop
                    .map(|told| carrying!(map, Told<ItemOver, N>, move |over: &ItemOver| told(over).mapped(&map))),
                pinch: pinch.map(|told| carrying!(map, Told<Pinch, N>, move |pinch: &Pinch| told(pinch).mapped(&map))),
                scroll: scroll
                    .map(|scroll| carrying!(map, Scrolled<N>, move |event: &ScrollEvent| scroll(event).mapped(&map))),
                swipes: swipes
                    .into_iter()
                    .map(|Swiper { way, from, follow }| Swiper {
                        way,
                        from,
                        follow: carrying!(map, Swiped<N>, move |swipe: &Swipe| follow(swipe).mapped(&map)),
                    })
                    .collect(),
                shortcuts: shortcuts.into_iter().map(|(shortcut, action)| (shortcut, action.mapped(map))).collect(),
                change: change.map(|change| carrying!(map, Changed<N>, move |text: &str| change(text).mapped(&map))),
                submit: submit.map(|action| action.mapped(map)),
                dismiss: dismiss.map(|action| action.mapped(map)),
                context: context.map(|context| carrying!(map, Located<N>, move |at: Point| context(at).mapped(&map))),
                adjust: adjust.map(|adjust| carrying!(map, Adjusted<N>, move |value: f32| adjust(value).mapped(&map))),
                commands: commands.into_iter().map(|command| command.mapped(map)).collect(),
                shortcut: shortcut.map(|told| {
                    carrying!(map, Arc<dyn Fn(Shortcut) -> Action<N> + Send + Sync>, move |pressed: Shortcut| told(
                        pressed
                    )
                    .mapped(&map))
                }),
                keys: keys.map(|told| carrying!(map, KeysSeen<N>, move |seen: &SeenKey| told(seen).mapped(&map))),
                plugins,
                link: link.map(|link| carrying!(map, Changed<N>, move |to: &str| link(to).mapped(&map))),
                edited: edited
                    .map(|edited| carrying!(map, Told<Edits, N>, move |edits: &Edits| edited(edits).mapped(&map))),
                rich: rich
                    .map(|rich| carrying!(map, Told<RichText, N>, move |words: &RichText| rich(words).mapped(&map))),
                selected: selected.map(
                    |selected| carrying!(map, Told<Selected, N>, move |now: &Selected| selected(now).mapped(&map)),
                ),
                compose: compose
                    .map(|compose| carrying!(map, Changed<N>, move |text: &str| compose(text).mapped(&map))),
                paste: paste.map(|paste| carrying!(map, Changed<N>, move |text: &str| paste(text).mapped(&map))),
                replaced: replaced.map(
                    |replaced| carrying!(map, Told<Replaced, N>, move |what: &Replaced| replaced(what).mapped(&map)),
                ),
                told: told
                    .into_iter()
                    .map(|(name, told)| {
                        (name, carrying!(map, Told<Data, N>, move |data: &Data| told(data).mapped(&map)))
                    })
                    .collect(),
                actions: actions
                    .into_iter()
                    .map(|NamedAction { name, description, action }| NamedAction {
                        name,
                        description,
                        action: action.mapped(map),
                    })
                    .collect(),
            })
        });
        Element {
            kind,
            style: self.style,
            paint: self.paint,
            states: self.states,
            key: self.key,
            maker: self.maker,
            children: self.children.into_iter().map(|child| child.mapped(map)).collect(),
            handlers,
            focusable: self.focusable,
            blocks_pointer: self.blocks_pointer,
            motion: self.motion,
            transform: self.transform,
            group: self.group,
            clips: self.clips,
            cursor: self.cursor,
            semantics: self.semantics,
            hint: self.hint,
            selectable: self.selectable,
            bare: self.bare,
            sticks: self.sticks,
            culls: self.culls,
            selection_group: self.selection_group,
            selection_column: self.selection_column,
            transition: self.transition,
            focus_scope: self.focus_scope,
            autofocus: self.autofocus,
            place: self.place,
            effect: self.effect,
            entry: self.entry,
            native: self.native,
            provides: self.provides,
        }
    }
}

pub trait IntoChildren<M> {
    fn add_to(self, children: &mut Vec<Element<M>>);
}

impl<M> IntoChildren<M> for Element<M> {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.push(self);
    }
}

impl<M> IntoChildren<M> for Option<Element<M>> {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.push(self.unwrap_or_else(|| Element::from_kind(Kind::Hole)));
    }
}

impl<M> IntoChildren<M> for Option<Vec<Element<M>>> {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.extend(self.into_iter().flatten());
    }
}

impl<M> IntoChildren<M> for Vec<Element<M>> {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.extend(self);
    }
}

impl<M, const COUNT: usize> IntoChildren<M> for [Element<M>; COUNT] {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.extend(self);
    }
}

impl<M> IntoChildren<M> for &str {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.push(text(self));
    }
}

impl<M> IntoChildren<M> for String {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.push(text(self));
    }
}

impl<M> IntoChildren<M> for &String {
    fn add_to(self, children: &mut Vec<Element<M>>) {
        children.push(text(self.as_str()));
    }
}
