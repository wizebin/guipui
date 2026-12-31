pub mod assistant;
pub mod commands;
pub mod documents;
pub mod fields;
pub mod files;
pub mod layers;
pub mod pointer;
pub mod points;

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use guipui::event::{Direction, Modifiers};
use guipui::file::File;
use guipui::geometry::Point as UiPoint;
use guipui::geometry::Rect as UiRect;
use guipui::keymap::Keymap;
use guipui::platform::Platform;
use kurbo::{Point, Rect, Vec2};

use self::assistant::Ask;
use crate::camera::Camera;
use crate::document::Document;
use crate::editor::Editor;
use crate::operate::arrange::move_by;
use crate::operate::masking::is_masked;
use crate::operate::painting::{Channel, Coat};
use crate::operate::{Outcome, Refusal};
use crate::path::PathData;
use crate::render::{Frame, Job, Split, Studio, Typefaces, Window};
use crate::scene::Scene;
use crate::snap::Guide;
use crate::values::Ink;
use crate::xml::Key;

use commands::Command;
use documents::{Chosen, Errand, NEW_PAGE, Then};
use fields::{Field, Picking, Words};
use files::OpenFile;
use layers::LayerDrag;
use pointer::Gesture;

const WHEEL_ZOOM: f64 = 0.0025;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,
    Nodes,
    Gradient,
    Pan,
    Rectangle,
    Ellipse,
    Line,
    Triangle,
    Polygon,
    Star,
    Pen,
    Pencil,
}

impl Tool {
    pub const ALL: [Tool; 12] = [
        Tool::Select,
        Tool::Nodes,
        Tool::Gradient,
        Tool::Pan,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Line,
        Tool::Triangle,
        Tool::Polygon,
        Tool::Star,
        Tool::Pen,
        Tool::Pencil,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Nodes => "Edit points",
            Tool::Gradient => "Gradient direction",
            Tool::Pan => "Pan",
            Tool::Rectangle => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Line => "Line",
            Tool::Triangle => "Triangle",
            Tool::Polygon => "Polygon",
            Tool::Star => "Star",
            Tool::Pen => "Pen",
            Tool::Pencil => "Pencil",
        }
    }

    pub fn letter(self) -> char {
        match self {
            Tool::Select => 'v',
            Tool::Nodes => 'a',
            Tool::Gradient => 'd',
            Tool::Pan => 'h',
            Tool::Rectangle => 'r',
            Tool::Ellipse => 'e',
            Tool::Line => 'l',
            Tool::Triangle => 't',
            Tool::Polygon => 'g',
            Tool::Star => 's',
            Tool::Pen => 'p',
            Tool::Pencil => 'b',
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Tool::Select => "Click to select, double-click to go into a group. Shift adds, Alt drags a copy",
            Tool::Nodes => "Drag points, handles and arcs. Double-click an edge to add a point",
            Tool::Gradient => "Drag the ends to aim the gradient. Shift holds an angle",
            Tool::Pan => "Drag to move around. Hold Space to do it from any tool",
            Tool::Rectangle => "Drag out a rectangle. Shift makes a square, Alt draws from the middle",
            Tool::Ellipse => "Drag out an ellipse. Shift makes a circle, Alt draws from the middle",
            Tool::Line => "Drag out a line. Shift holds an angle",
            Tool::Triangle => "Drag out a triangle. Shift makes its sides equal",
            Tool::Polygon => "Drag out from the middle. Shift holds an angle",
            Tool::Star => "Drag out from the middle. Shift holds an angle",
            Tool::Pen => "Click for corners, drag for curves. Click the first point to close, Enter to finish",
            Tool::Pencil => "Draw freehand",
        }
    }

    pub fn draws(self) -> bool {
        !matches!(self, Tool::Select | Tool::Nodes | Tool::Gradient | Tool::Pan)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Popup {
    Context(UiPoint),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Unsaved(Then),
    ChangedElsewhere,
    PageSize,
    Shortcuts,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Down { at: UiPoint, modifiers: Modifiers, twice: bool },
    Drag(UiPoint, Modifiers),
    Up(UiPoint, Modifiers),
    Hover(UiPoint),
    Unhover,
    Wheel { delta: UiPoint, at: UiPoint, modifiers: Modifiers },
    Context(UiPoint),
    SpaceHeld(bool),
    MiddleDrag(Option<UiPoint>),
    Nudge(Direction, bool),
    Escape,
    Enter,
    Backspace,
    Letters(String),
    PickTool(Tool),
    Do(Command),
    CloseMenu,
    CloseDialog,
    DialogSave,
    DialogDiscard,
    Set(Field, f64),
    LetGo,
    SetWords(Words, String),
    Paint(Channel, Coat),
    SwitchGradient { channel: Channel, radial: bool },
    SetInk { ink: Ink, shade: [f64; 3] },
    Pick(Option<Picking>),
    MoveStop { channel: Channel, stop: usize, offset: f64 },
    AddStop(Channel),
    RemoveStop(Channel, usize),
    SetCap(usize),
    SetJoin(usize),
    SetDashes(usize),
    LayerDown { key: Key, modifiers: Modifiers },
    LayerDrag { key: Key, down: f32 },
    LayerUp,
    LayerPress(Key),
    LayerOpen(Key, bool),
    LayerHide(Key, bool),
    Chosen(Chosen),
    Dropped(File),
    Dismiss,
    Ask(Ask),
    Remap(Keymap),
    Clients { names: Vec<String>, finished: bool },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nodes {
    pub chosen: BTreeSet<usize>,
    pub segment: Option<usize>,
}

impl Nodes {
    pub fn clear(&mut self) {
        *self = Nodes::default();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub fill: Coat,
    pub stroke: Coat,
    pub width: f64,
    pub sides: usize,
    pub tips: usize,
    pub inner: f64,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            fill: Coat::Solid(Ink::rgb(0x5b, 0x8d, 0xef)),
            stroke: Coat::Bare,
            width: 2.0,
            sides: 6,
            tips: 5,
            inner: 0.45,
        }
    }
}

pub struct Live {
    pub session: u64,
    pub moving: Arc<HashSet<Key>>,
    pub slides: bool,
    pub before: Document,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub words: String,
    pub bad: bool,
}

pub struct App {
    pub editor: Editor,
    pub scene: Arc<Scene>,
    pub masked: bool,
    pub unsaved: bool,
    typefaces: Typefaces,
    studio: Studio,
    pub camera: Camera,
    pub canvas: UiRect,
    pub density: f32,
    pub tool: Tool,
    pub gesture: Option<Gesture>,
    pub live: Option<Live>,
    sessions: u64,
    slid: Option<(u64, Vec2)>,
    pub frame: Option<Frame>,
    asked: Option<(u64, Window, Option<u64>)>,
    pub hover: Option<Key>,
    pub pointer: Option<UiPoint>,
    pub scope: Option<Key>,
    pub nodes: Nodes,
    pub pen: Option<PathData>,
    pub guides: Vec<Guide>,
    pub space_held: bool,
    middle: Option<UiPoint>,
    pub popup: Option<Popup>,
    pub dialog: Option<Dialog>,
    pub picking: Option<Picking>,
    pub style: Style,
    pub open_layers: HashSet<Key>,
    pub layer_drag: Option<LayerDrag>,
    layer_modifiers: Option<Modifiers>,
    pub file: Option<OpenFile>,
    after_save: Option<Then>,
    pub errands: Vec<Errand>,
    clipboard: Box<dyn Platform>,
    pastes: usize,
    pub notice: Option<Notice>,
    pub clients: Vec<String>,
    pub keymap: Keymap,
    pub native_menus: bool,
    pub snapping: bool,
    pub grid: bool,
    pub dark: bool,
}

impl App {
    pub fn new(typefaces: Typefaces, studio: Studio, clipboard: impl Platform + 'static) -> App {
        let document = Document::blank(NEW_PAGE.0, NEW_PAGE.1);
        App {
            editor: Editor::new(document, typefaces.clone()),
            scene: Arc::default(),
            masked: false,
            unsaved: false,
            typefaces,
            studio,
            camera: Camera::default(),
            canvas: UiRect::default(),
            density: 1.0,
            tool: Tool::Select,
            gesture: None,
            live: None,
            sessions: 0,
            slid: None,
            frame: None,
            asked: None,
            hover: None,
            pointer: None,
            scope: None,
            nodes: Nodes::default(),
            pen: None,
            guides: Vec::new(),
            space_held: false,
            middle: None,
            popup: None,
            dialog: None,
            picking: None,
            style: Style::default(),
            open_layers: HashSet::new(),
            layer_drag: None,
            layer_modifiers: None,
            file: None,
            after_save: None,
            errands: Vec::new(),
            clipboard: Box::new(clipboard),
            pastes: 0,
            notice: None,
            clients: Vec::new(),
            keymap: Keymap::default(),
            native_menus: false,
            snapping: true,
            grid: true,
            dark: true,
        }
    }

    fn forget_work(&mut self) {
        self.gesture = None;
        self.live = None;
        self.slid = None;
        self.hover = None;
        self.scope = None;
        self.nodes.clear();
        self.pen = None;
        self.guides.clear();
        self.picking = None;
        self.open_layers.clear();
        self.layer_drag = None;
        self.notice = None;
        self.pastes = 0;
        self.tool = Tool::Select;
    }

    pub fn look_at(&mut self, canvas: UiRect, density: f32) -> bool {
        if (canvas, density) == (self.canvas, self.density) || canvas.is_empty() {
            return false;
        }
        let first = self.canvas.is_empty();
        self.canvas = canvas;
        self.density = density;
        if first {
            self.camera.show(self.editor.drawing.document().page(), canvas.size());
        }
        self.refresh();
        true
    }

    pub fn showing(&self) -> Rect {
        let far = self.camera.to_page(UiPoint::new(self.canvas.width, self.canvas.height));
        Rect::from_points(self.camera.corner, far)
    }

    pub fn say(&mut self, words: String) {
        self.notice = Some(Notice { words, bad: false });
    }

    pub fn complain(&mut self, words: String) {
        self.notice = Some(Notice { words, bad: true });
    }

    fn report(&mut self, done: Outcome<()>) {
        if let Err(refusal) = done {
            self.complain(refusal.to_string());
        }
    }

    pub fn update(&mut self, message: Msg) -> bool {
        if let Msg::Hover(at) = message {
            return self.hover_at(at);
        }
        // Only a number is told when it's let go of.
        let goes_on = matches!(message, Msg::Set(..));
        self.act(message);
        if !goes_on {
            self.editor.end_run();
        }
        self.refresh();
        true
    }

    fn act(&mut self, message: Msg) {
        // Shortcuts reach here from under a dialog as well.
        let behind = matches!(
            message,
            Msg::Do(_)
                | Msg::Nudge(..)
                | Msg::Letters(_)
                | Msg::Backspace
                | Msg::PickTool(_)
                | Msg::Escape
                | Msg::Enter
        );
        if behind && self.dialog.is_some() {
            return;
        }
        if matches!(message, Msg::Do(_) | Msg::PickTool(_)) {
            self.popup = None;
            self.finish_gesture();
        }
        match message {
            Msg::Down { at, modifiers, twice } => self.press(at, modifiers, twice),
            Msg::Drag(at, modifiers) => self.drag(at, modifiers),
            Msg::Up(at, modifiers) => self.release(at, modifiers),
            Msg::Hover(_) => {}
            Msg::Unhover => (self.hover, self.pointer) = (None, None),
            Msg::Wheel { delta, at, modifiers } => self.wheel(delta, at, modifiers),
            Msg::Context(at) => self.open_context(at),
            Msg::SpaceHeld(held) => self.space_held = held,
            Msg::MiddleDrag(at) => self.middle_drag(at),
            Msg::Nudge(direction, far) => self.nudge(direction, far),
            Msg::Escape => self.escape(),
            Msg::Enter => self.finish_pen(false),
            Msg::Backspace => self.backspace(),
            Msg::Letters(letters) => {
                let letter = letters.chars().flat_map(char::to_lowercase).next();
                if let Some(tool) = Tool::ALL.into_iter().find(|tool| Some(tool.letter()) == letter) {
                    self.pick_tool(tool);
                }
            }
            Msg::Ask(ask) => self.answer(ask),
            Msg::Remap(keymap) => {
                self.keymap = keymap;
                self.errands.push(Errand::SaveShortcuts);
            }
            Msg::Clients { names, finished } => {
                self.clients = names;
                if finished {
                    self.guard(Then::Close);
                }
            }
            Msg::PickTool(tool) => self.pick_tool(tool),
            Msg::Do(command) => self.command(command),
            Msg::CloseMenu => self.popup = None,
            Msg::CloseDialog => {
                self.dialog = None;
                self.after_save = None;
            }
            Msg::DialogSave => match self.dialog.take() {
                Some(Dialog::Unsaved(then)) => {
                    self.after_save = Some(then);
                    self.save();
                }
                Some(Dialog::ChangedElsewhere) => self.save_anyway(),
                _ => {}
            },
            Msg::DialogDiscard => match self.dialog.take() {
                Some(Dialog::Unsaved(then)) => self.go_on(then),
                Some(Dialog::ChangedElsewhere) => self.save_as(),
                _ => {}
            },
            Msg::Set(field, value) => self.set_field(field, value),
            Msg::LetGo => {}
            Msg::SetWords(words, text) => self.set_words(words, &text),
            Msg::Paint(channel, coat) => self.paint(channel, &coat, "paint"),
            Msg::SwitchGradient { channel, radial } => self.switch_gradient(channel, radial),
            Msg::SetInk { ink, shade } => self.set_ink(ink, shade),
            Msg::Pick(picking) => self.picking = picking,
            Msg::MoveStop { channel, stop, offset } => self.move_stop(channel, stop, offset),
            Msg::AddStop(channel) => self.add_stop(channel),
            Msg::RemoveStop(channel, stop) => self.remove_stop(channel, stop),
            Msg::SetCap(place) => self.set_cap(place),
            Msg::SetJoin(place) => self.set_join(place),
            Msg::SetDashes(place) => self.set_dashes(place),
            Msg::LayerDown { modifiers, .. } => self.layer_modifiers = Some(modifiers),
            Msg::LayerDrag { key, down } => self.drag_layer(key, down),
            Msg::LayerUp => self.drop_layer(),
            Msg::LayerPress(key) => self.press_layer(key),
            Msg::LayerOpen(key, open) => {
                if open {
                    self.open_layers.insert(key);
                } else {
                    self.open_layers.remove(&key);
                }
            }
            Msg::LayerHide(key, hidden) => self.hide_layer(key, hidden),
            Msg::Chosen(chosen) => self.chosen(chosen),
            Msg::Dropped(file) => {
                if self.dialog.is_none() {
                    self.finish_gesture();
                    self.import_file(&file);
                }
            }
            Msg::Dismiss => self.notice = None,
        }
    }

    pub fn pick_tool(&mut self, tool: Tool) {
        self.finish_pen(false);
        if self.tool != tool {
            self.nodes.clear();
        }
        self.tool = tool;
        self.notice = None;
    }

    fn escape(&mut self) {
        if self.live.is_some() {
            self.cancel_live();
        } else if self.pen.is_some() {
            self.finish_pen(false);
        } else if !self.nodes.chosen.is_empty() || self.nodes.segment.is_some() {
            self.nodes.clear();
        } else if self.tool != Tool::Select {
            self.pick_tool(Tool::Select);
        } else if !self.editor.selection().is_empty() {
            match self.scope.take() {
                Some(scope) => {
                    self.editor.select([scope]);
                    self.scope = self.scene.parent(scope);
                }
                None => self.editor.select([]),
            }
        }
    }

    fn backspace(&mut self) {
        match &mut self.pen {
            Some(pen) => {
                pen.segments.pop();
                if pen.segments.is_empty() {
                    self.pen = None;
                }
            }
            None => self.command(Command::Delete),
        }
    }

    fn nudge(&mut self, direction: Direction, far: bool) {
        let step = if far { 10.0 } else { 1.0 };
        let by = match direction {
            Direction::Up => Vec2::new(0.0, -step),
            Direction::Down => Vec2::new(0.0, step),
            Direction::Left => Vec2::new(-step, 0.0),
            Direction::Right => Vec2::new(step, 0.0),
        };
        if self.tool == Tool::Nodes && !self.nodes.chosen.is_empty() {
            let done = self.nudge_points(by);
            return self.report(done);
        }
        let chosen = self.editor.selection().to_vec();
        if !chosen.is_empty() {
            let done = self.editor.adjust("move", "nudge", |drawing| move_by(drawing, &chosen, by));
            self.report(done);
        }
    }

    fn wheel(&mut self, delta: UiPoint, at: UiPoint, modifiers: Modifiers) {
        if modifiers.control || modifiers.meta {
            let zoom = self.camera.zoom * (-f64::from(delta.y) * WHEEL_ZOOM).exp();
            self.camera.zoom_at(at, zoom);
        } else {
            self.camera.pan(delta);
        }
    }

    pub fn zoom_middle(&mut self, zoom: f64) {
        self.camera.zoom_at(UiPoint::new(self.canvas.width * 0.5, self.canvas.height * 0.5), zoom);
    }

    fn middle_drag(&mut self, at: Option<UiPoint>) {
        if let (Some(from), Some(to)) = (self.middle, at) {
            self.camera.pan(UiPoint::new(from.x - to.x, from.y - to.y));
        }
        self.middle = at;
    }

    fn begin(&mut self, keys: impl IntoIterator<Item = Key>, slides: bool) {
        self.sessions += 1;
        let before = self.editor.drawing.document().clone();
        let moving = Arc::new(keys.into_iter().collect());
        self.live = Some(Live { session: self.sessions, moving, slides, before });
        self.editor.drawing.hold_measures = !slides;
    }

    fn finish_live(&mut self, label: &str) {
        self.guides.clear();
        self.editor.drawing.settle();
        let Some(live) = self.live.take() else { return };
        if live.before.write() == self.editor.drawing.document().write() {
            self.editor.drawing.replace(live.before);
        } else {
            self.editor.record(label, live.before);
        }
    }

    fn cancel_live(&mut self) {
        self.guides.clear();
        self.gesture = None;
        self.editor.drawing.settle();
        if let Some(live) = self.live.take() {
            self.editor.drawing.replace(live.before);
            self.editor.select(self.editor.selection().to_vec());
        }
    }

    pub fn sliding(&self) -> Vec2 {
        match (&self.gesture, &self.live) {
            (Some(Gesture::Move(moving)), Some(live)) if live.slides => moving.by,
            _ => Vec2::ZERO,
        }
    }

    pub fn slid_since(&self, frame: &Frame) -> Vec2 {
        match (&self.live, self.slid) {
            (Some(live), _) if Some(live.session) == frame.session => self.sliding(),
            (_, Some((session, by))) if Some(session) == frame.session => by,
            _ => Vec2::ZERO,
        }
    }

    fn split(&self) -> Option<Split> {
        let live = self.live.as_ref()?;
        let moving: Vec<Key> = live.moving.iter().copied().collect();
        let reach = self.scene.painted_bounds(&moving).unwrap_or(Rect::ZERO);
        Some(Split { session: live.session, moving: live.moving.clone(), slides: live.slides, reach })
    }

    pub fn refresh(&mut self) {
        self.scene = self.editor.drawing.scene();
        if self.scope.is_some_and(|scope| self.scene.item(scope).is_none()) {
            self.scope = None;
        }
        if self.live.is_none() {
            self.unsaved = self.editor.is_unsaved();
        }
        let document = self.editor.drawing.document();
        let masked = |key: &Key| document.find(*key).is_some_and(|element| is_masked(&self.editor.drawing, &element));
        self.masked = self.editor.selection().iter().any(masked);
        let scale = self.camera.zoom * f64::from(self.density);
        let physical = |side: f32| (side * self.density).round().max(0.0) as u32;
        let (width, height) = (physical(self.canvas.width), physical(self.canvas.height));
        if width == 0 || height == 0 {
            return;
        }
        let window = Window { corner: self.camera.corner, scale, width, height };
        let split = self.split();
        let session = split.as_ref().map(|split| split.session);
        let revision = self.editor.drawing.revision();
        if self.asked != Some((revision, window, session)) {
            self.asked = Some((revision, window, session));
            let document = self.editor.drawing.document().clone();
            self.studio.ask(Job { revision, document, window, split });
        }
        self.collect();
    }

    pub fn collect(&mut self) -> bool {
        let Some(frame) = self.studio.collect() else { return false };
        if let Some(problem) = &frame.problem {
            self.complain(format!("This can't be drawn: {problem}"));
        }
        if self.slid.is_some_and(|(session, _)| frame.session != Some(session)) {
            self.slid = None;
        }
        self.frame = Some(frame);
        true
    }

    pub fn page_point(&self, at: UiPoint) -> Point {
        self.camera.to_page(at)
    }

    fn unsuitable<T>(why: &'static str) -> Outcome<T> {
        Err(Refusal::Unsuitable(why))
    }
}
