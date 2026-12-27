use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::Arc;

use guipui::event::{PointerEvent, PointerPhase, ScrollEvent};
use guipui::file::File;
use guipui::geometry::{Point, Size};
use web_time::Instant;

use crate::brush::{Brush, Stroke, Tip};
use crate::camera::Camera;
use crate::color::{Shade, from_hex, to_hex};
use crate::document::{Anchor, Copied, Document, LARGEST_SIDE, LONGEST_HOLD, MOST_FRAMES, MOST_LAYERS, trimmed_name};
use crate::export::{Kind, Order, Stopped, Watch};
use crate::fill::fill;
use crate::format::{EXTENSION, Project};
use crate::history::{History, Run, Step};
use crate::platform::KINDS;
use crate::playback::Playback;
use crate::raster::{Area, CLEAR, Raster, Tiling};
use crate::stage::{MOST_ONIONS, Onion, Scene, SharedStage};

pub const RATES: [u16; 9] = [6, 8, 12, 15, 24, 25, 30, 50, 60];
pub const PERCENTS: [u32; 3] = [100, 50, 25];
const RECENT: usize = 12;
const WIDEST: f32 = 200.0;
const FILL_TOLERANCE: u8 = 60;
const ZOOM_STEP: f32 = 1.25;
const WHEEL_ZOOM: f32 = 250.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Eraser,
    Fill,
    Picker,
    Hand,
}

impl Tool {
    pub const ALL: [Tool; 5] = [Tool::Pen, Tool::Eraser, Tool::Fill, Tool::Picker, Tool::Hand];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump {
    First,
    Back,
    On,
    Last,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Then {
    New,
    Open,
    OpenFile(File),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    White,
    Black,
    Current,
    Kept([u8; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasForm {
    pub kept: Option<[u8; 3]>,
    pub width: String,
    pub height: String,
    pub anchor: Anchor,
    pub paper: Paper,
    pub transparent: bool,
}

impl CanvasForm {
    pub fn size(&self) -> Option<Tiling> {
        let side = |text: &str| text.trim().parse().ok().filter(|side| (1..=LARGEST_SIDE).contains(side));
        Some(Tiling { width: side(&self.width)?, height: side(&self.height)? })
    }
}

#[derive(Clone, Debug)]
pub enum Dialog {
    Canvas(CanvasForm),
    Export { kind: Kind, percent: u32 },
    Exporting { kind: Kind, watch: Arc<Watch> },
    Unsaved(Then),
    Problem { title: String, detail: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    Open,
    Save,
    Export { kind: Kind, percent: u32 },
}

#[derive(Clone, Debug)]
pub enum Effect {
    Ask { purpose: Purpose, name: String },
    Load(File),
    Save { project: Project, file: File },
    Export { order: Order, watch: Arc<Watch> },
    Play { started: Instant, rate: u16 },
    Close,
}

#[derive(Clone, Debug)]
pub enum News {
    Picked {
        purpose: Purpose,
        file: Option<File>,
    },
    Loaded {
        file: File,
        result: Result<Project, String>,
    },
    Saved {
        document: Arc<Document>,
        file: File,
        result: Result<(), String>,
    },
    Exported {
        file: File,
        result: Result<(), Stopped>,
    },
    /// Time has passed, for what goes on by itself.
    Tick,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Tool(Tool),
    Size(f32),
    SizeBy(f32),
    Opacity(f32),
    Smoothing(f32),
    Square { saturation: f32, value: f32 },
    Hue(f32),
    HexTyped(String),
    HexDone,
    Color([u8; 3]),
    Pointer(PointerEvent),
    Hover(Option<Point>),
    Scrolled(ScrollEvent),
    Pan(Point),
    Zoom { closer: bool },
    ZoomFit,
    ZoomWhole,
    Jump(Jump),
    PickFrame { index: usize, extend: bool },
    PressFrame(usize),
    Scrub(f32),
    AddFrame,
    DuplicateFrames,
    DeleteFrames,
    CopyFrames,
    CutFrames,
    PasteFrames,
    ClearDrawing,
    HoldBy(i32),
    DragFrame { id: u64, by: i32 },
    MoveFrame(i32),
    Dropped,
    TogglePlay,
    ToggleLoop,
    Rate(u16),
    ToggleOnion,
    OnionBefore(i32),
    OnionAfter(i32),
    OnionStrength(f32),
    PickLayer(u64),
    AddLayer,
    DeleteLayer,
    MoveLayer(i32),
    DragLayer { id: u64, by: i32 },
    ToggleVisible(u64),
    ToggleLocked(u64),
    LayerOpacity(f32),
    Rename(u64),
    RenameTyped(String),
    RenameDone,
    RenameCancel,
    Undo,
    Redo,
    New,
    Open,
    OpenFile(File),
    Save,
    SaveAs,
    Export,
    CanvasSize,
    Form(CanvasForm),
    FormDone,
    ExportAs { kind: Kind, percent: u32 },
    ExportChosen,
    ExportStop,
    CloseDialog,
    SaveFirst,
    Discard,
    Close,
    News(News),
}

pub struct App {
    pub document: Arc<Document>,
    pub frame: usize,
    pub selected_from: usize,
    pub layer: usize,
    pub tool: Tool,
    pub pen_size: f32,
    pub eraser_size: f32,
    pub opacity: f32,
    pub smoothing: f32,
    pub shade: Shade,
    pub hex: Option<String>,
    pub recent: Vec<[u8; 3]>,
    pub onion: Onion,
    pub looping: bool,
    pub camera: Camera,
    pub stage: SharedStage,
    pub stage_size: Size,
    pub hover: Option<Point>,
    pub renaming: Option<(u64, String)>,
    pub dialog: Option<Dialog>,
    pub notice: Option<String>,
    pub file: Option<File>,
    pub playing: Option<Playback>,
    pub grabbing: bool,
    pub effects: Vec<Effect>,
    pub copied: Option<Copied>,
    saved: Arc<Document>,
    after_saving: Option<Then>,
    stroke: Option<Stroke>,
    panned_from: Option<Point>,
    history: History,
}

fn percent(share: f32) -> f32 {
    (share * 100.0).round() / 100.0
}

fn stepped(count: u8, by: i32) -> u8 {
    (i32::from(count) + by).clamp(0, i32::from(MOST_ONIONS)) as u8
}

fn with_extension(file: File, extension: &str) -> Result<File, String> {
    let Some(path) = file.path() else { return Ok(file) };
    if path.extension().is_some_and(|found| found.eq_ignore_ascii_case(extension)) {
        return Ok(file);
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{extension}"));
    let full = path.with_file_name(&name);
    match full.exists() {
        true => Err(format!("There's already a file called {}.", name.to_string_lossy())),
        false => Ok(File::at(full)),
    }
}

impl App {
    pub fn new(document: Document) -> App {
        let document = Arc::new(document);
        let stage_size = Size::new(800.0, 500.0);
        App {
            frame: 0,
            selected_from: 0,
            layer: 0,
            tool: Tool::Pen,
            pen_size: 6.0,
            eraser_size: 24.0,
            opacity: 1.0,
            smoothing: 0.35,
            shade: Shade::of([32, 36, 48]),
            hex: None,
            recent: vec![[32, 36, 48], [229, 57, 53], [251, 192, 45], [67, 160, 71], [30, 136, 229], [142, 36, 170]],
            onion: Onion::default(),
            looping: true,
            camera: Camera::fitting(stage_size, document.size),
            stage: SharedStage::new(),
            stage_size,
            hover: None,
            renaming: None,
            dialog: None,
            notice: None,
            file: None,
            playing: None,
            grabbing: false,
            effects: Vec::new(),
            copied: None,
            saved: document.clone(),
            after_saving: None,
            stroke: None,
            panned_from: None,
            history: History::default(),
            document,
        }
    }

    pub fn color(&self) -> [u8; 3] {
        self.shade.rgb()
    }

    pub fn size(&self) -> f32 {
        if self.tool == Tool::Eraser { self.eraser_size } else { self.pen_size }
    }

    pub fn size_share(&self) -> f32 {
        ((self.size() - 1.0) / (WIDEST - 1.0)).sqrt()
    }

    pub fn selected(&self) -> RangeInclusive<usize> {
        self.frame.min(self.selected_from)..=self.frame.max(self.selected_from)
    }

    pub fn unsaved(&self) -> bool {
        !Arc::ptr_eq(&self.saved, &self.document)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn drawing(&self) -> bool {
        self.stroke.is_some()
    }

    pub fn name(&self) -> String {
        let name = self.file.as_ref().and_then(|file| Path::new(file.name()).file_stem());
        name.map_or("Untitled".to_owned(), |name| name.to_string_lossy().into_owned())
    }

    pub fn title(&self) -> String {
        format!("{}{}", self.name(), if self.unsaved() { " (edited)" } else { "" })
    }

    pub fn refresh(&mut self) -> usize {
        let onion = Some(self.onion).filter(|onion| onion.on && self.playing.is_none());
        let drawing = self.stroke.as_ref().map(|stroke| (self.layer, stroke.drawn()));
        let scene = Scene::new(&self.document, self.frame, onion, drawing);
        self.stage.lock().show(scene)
    }

    pub fn stage_resized(&mut self, size: Size) {
        self.stage_size = size;
        if self.camera.fits {
            self.camera = Camera::fitting(size, self.document.size);
        }
    }

    pub fn play(&mut self, now: Instant) -> bool {
        let Some(playing) = self.playing else { return false };
        let before = self.frame;
        match playing.frame(&self.document, self.looping, now) {
            Some(frame) => self.go(frame),
            None => {
                self.go(self.document.frames.len() - 1);
                self.playing = None;
                return true;
            }
        }
        self.frame != before
    }

    fn go(&mut self, frame: usize) {
        self.frame = frame.min(self.document.frames.len() - 1);
        self.selected_from = self.frame;
    }

    fn step(&self, run: Option<Run>, tiles: usize) -> Step {
        Step::new(self.document.clone(), self.frame, self.layer, run, tiles)
    }

    fn edit(&mut self, run: Option<Run>, change: impl FnOnce(&mut Document)) {
        self.history.record(self.step(run, 0));
        change(Arc::make_mut(&mut self.document));
    }

    fn put_drawing(&mut self, raster: Raster) {
        let tiles = raster.changed_tiles(self.document.cell(self.layer, self.frame)).len();
        self.history.record(self.step(None, tiles));
        Arc::make_mut(&mut self.document).set_cell(self.layer, self.frame, raster);
    }

    fn restore(&mut self, step: Step) {
        self.document = step.document;
        self.layer = step.layer.min(self.document.layers.len() - 1);
        self.go(step.frame);
        if self.camera.fits {
            self.camera = Camera::fitting(self.stage_size, self.document.size);
        }
    }

    fn remember_color(&mut self) {
        let color = self.color();
        self.recent.retain(|recent| *recent != color);
        self.recent.insert(0, color);
        self.recent.truncate(RECENT);
    }

    fn finish_stroke(&mut self) {
        if let Some(drawn) = self.stroke.take().and_then(Stroke::finish) {
            self.put_drawing(drawn);
            if self.tool == Tool::Pen {
                self.remember_color();
            }
        }
    }

    fn may_draw(&mut self) -> bool {
        let layer = &self.document.layers[self.layer];
        let reason = match (layer.visible, layer.locked) {
            (false, _) => "is hidden",
            (_, true) => "is locked",
            _ => return true,
        };
        self.notice = Some(format!("{} {reason}, so it can't be drawn on.", layer.name));
        false
    }

    fn pointer(&mut self, event: &PointerEvent) {
        self.hover = Some(event.local);
        let at = self.camera.to_canvas(self.stage_size, event.local);
        if event.phase == PointerPhase::Down {
            self.notice = None;
            if self.grabbing || self.tool == Tool::Hand {
                self.panned_from = Some(event.local);
                return;
            }
        }
        if let Some(from) = self.panned_from {
            self.camera.pan(event.local - from, self.document.size);
            self.panned_from = (event.phase != PointerPhase::Up).then_some(event.local);
            return;
        }
        let tool = if event.modifiers.alt && !self.drawing() { Tool::Picker } else { self.tool };
        match (tool, event.phase) {
            (Tool::Pen | Tool::Eraser, PointerPhase::Down) if self.may_draw() => {
                let tip = if tool == Tool::Pen { Tip::Paint(self.color()) } else { Tip::Erase };
                let opacity = (self.opacity * 255.0).round() as u8;
                let brush = Brush { tip, size: self.size(), opacity, smoothing: self.smoothing };
                self.stroke = Some(Stroke::begin(self.document.cell(self.layer, self.frame), brush, at));
            }
            (Tool::Pen | Tool::Eraser, phase) => {
                if let Some(stroke) = &mut self.stroke {
                    stroke.extend(at);
                }
                if phase == PointerPhase::Up {
                    self.finish_stroke();
                }
            }
            (Tool::Fill, PointerPhase::Down) if self.on_canvas(at) && self.may_draw() => self.pour(at),
            (Tool::Picker, PointerPhase::Down | PointerPhase::Move) if self.on_canvas(at) => {
                let [red, green, blue, _] = self.document.pixel(self.frame, at.x as i32, at.y as i32);
                self.shade = self.shade.moved_to([red, green, blue]);
                self.hex = None;
            }
            _ => {}
        }
    }

    fn on_canvas(&self, at: Point) -> bool {
        let size = self.document.size;
        at.x >= 0.0 && at.y >= 0.0 && at.x < size.width as f32 && at.y < size.height as f32
    }

    fn pour(&mut self, at: Point) {
        let seen = self.document.flatten(self.frame, CLEAR);
        let layer = self.document.cell(self.layer, self.frame);
        let opacity = (self.opacity * 255.0).round() as u8;
        let place = (at.x as u32, at.y as u32);
        if let Some(filled) = fill(layer, &seen, place, self.color(), opacity, FILL_TOLERANCE) {
            self.put_drawing(filled);
            self.remember_color();
        }
    }

    fn scrolled(&mut self, event: &ScrollEvent) {
        let modifiers = event.modifiers;
        if modifiers.meta || modifiers.control || modifiers.alt {
            let factor = (-event.delta.y / WHEEL_ZOOM).clamp(-1.0, 1.0).exp();
            self.camera.zoom_by(factor, event.local, self.stage_size, self.document.size);
        } else {
            let by = match modifiers.shift && event.delta.x == 0.0 {
                true => Point::new(event.delta.y, 0.0),
                false => event.delta,
            };
            self.camera.pan(Point::new(-by.x, -by.y), self.document.size);
        }
    }

    fn insert(&mut self, copied: &Copied) {
        if self.document.frames.len() + copied.len() > MOST_FRAMES {
            self.notice = Some(format!("An animation can have up to {MOST_FRAMES} frames."));
            return;
        }
        let at = self.selected().end() + 1;
        self.edit(None, |document| document.insert_frames(at, copied));
        self.selected_from = at;
        self.frame = at + copied.len() - 1;
    }

    fn move_frame(&mut self, from: usize, by: i32, run: Option<Run>) {
        let to = (from as i32 + by).clamp(0, self.document.frames.len() as i32 - 1) as usize;
        if from != to {
            self.edit(run, |document| document.move_frame(from, to));
            self.go(to);
        }
    }

    fn move_layer(&mut self, from: usize, by: i32, run: Option<Run>) {
        let to = (from as i32 + by).clamp(0, self.document.layers.len() as i32 - 1) as usize;
        if from != to {
            self.edit(run, |document| document.move_layer(from, to));
            self.layer = to;
        }
    }

    fn layer_at(&self, id: u64) -> Option<usize> {
        self.document.layers.iter().position(|layer| layer.id == id)
    }

    fn finish_renaming(&mut self) {
        let Some((id, typed)) = self.renaming.take() else { return };
        let name = trimmed_name(&typed);
        if let Some(index) = self.layer_at(id).filter(|index| self.document.layers[*index].name != name)
            && !name.is_empty()
        {
            self.edit(None, |document| document.layer_mut(index).name = name);
        }
    }

    pub fn project(&self) -> Project {
        Project {
            document: self.document.clone(),
            onion: self.onion,
            looping: self.looping,
            frame: self.frame,
            layer: self.layer,
        }
    }

    fn replace(&mut self, project: Project, file: Option<File>) {
        self.camera = Camera::fitting(self.stage_size, project.document.size);
        self.saved = project.document.clone();
        self.document = project.document;
        self.onion = project.onion;
        self.looping = project.looping;
        self.layer = project.layer;
        self.go(project.frame);
        self.history = History::default();
        self.renaming = None;
        self.notice = None;
        self.file = file;
    }

    fn save(&mut self, file: Option<File>) {
        match file {
            Some(file) => self.effects.push(Effect::Save { project: self.project(), file }),
            None => {
                let name = format!("{}.{EXTENSION}", self.name());
                self.effects.push(Effect::Ask { purpose: Purpose::Save, name });
            }
        }
    }

    fn leave_for(&mut self, then: Then) {
        match self.unsaved() {
            true => self.dialog = Some(Dialog::Unsaved(then)),
            false => self.proceed(then),
        }
    }

    fn proceed(&mut self, then: Then) {
        match then {
            Then::New => {
                let size = self.document.size;
                self.dialog = Some(Dialog::Canvas(CanvasForm {
                    kept: None,
                    width: size.width.to_string(),
                    height: size.height.to_string(),
                    anchor: Anchor::default(),
                    paper: Paper::White,
                    transparent: false,
                }));
            }
            Then::Open => self.effects.push(Effect::Ask { purpose: Purpose::Open, name: String::new() }),
            Then::OpenFile(file) => self.effects.push(Effect::Load(file)),
            Then::Close => self.effects.push(Effect::Close),
        }
    }

    fn form_done(&mut self) {
        let Some(Dialog::Canvas(form)) = &self.dialog else { return };
        let Some(size) = form.size() else { return };
        let paper = match form.paper {
            Paper::White => [255; 3],
            Paper::Black => [0; 3],
            Paper::Current => self.color(),
            Paper::Kept(color) => color,
        };
        let (starting, anchor, transparent) = (form.kept.is_none(), form.anchor, form.transparent);
        self.dialog = None;
        if starting {
            let mut document = Document::new(size.width, size.height, self.document.rate);
            (document.paper, document.transparent) = (paper, transparent);
            let project = Project { document: Arc::new(document), frame: 0, layer: 0, ..self.project() };
            self.replace(project, None);
            return;
        }
        self.edit(None, |document| {
            if document.size != size {
                document.resize(size, anchor);
            }
            (document.paper, document.transparent) = (paper, transparent);
        });
        self.camera = Camera::fitting(self.stage_size, size);
    }

    fn problem(&mut self, title: &str, detail: String) {
        self.dialog = Some(Dialog::Problem { title: title.to_owned(), detail });
    }

    fn news(&mut self, news: News) {
        match news {
            News::Picked { file: None, .. } => self.after_saving = None,
            News::Picked { purpose: Purpose::Open, file: Some(file) } => self.effects.push(Effect::Load(file)),
            News::Picked { purpose: Purpose::Save, file: Some(file) } => match with_extension(file, EXTENSION) {
                Ok(file) => self.save(Some(file)),
                Err(reason) => {
                    self.after_saving = None;
                    self.problem("It wasn't saved", reason);
                }
            },
            News::Picked { purpose: Purpose::Export { kind, percent }, file: Some(file) } => {
                match with_extension(file, kind.extension()) {
                    Ok(file) => {
                        let watch = Arc::new(Watch::default());
                        let order = Order { document: self.document.clone(), kind, percent, file };
                        self.dialog = Some(Dialog::Exporting { kind, watch: watch.clone() });
                        self.effects.push(Effect::Export { order, watch });
                    }
                    Err(reason) => self.problem("It wasn't exported", reason),
                }
            }
            News::Loaded { file, result: Ok(project) } => self.replace(project, Some(file)),
            News::Loaded { result: Err(reason), .. } => self.problem("It couldn't be opened", reason),
            News::Saved { document, file, result: Ok(()) } => {
                self.saved = document;
                self.file = Some(file);
                self.notice = Some("Saved.".to_owned());
                if let Some(then) = self.after_saving.take() {
                    self.leave_for(then);
                }
            }
            News::Saved { result: Err(reason), .. } => {
                self.after_saving = None;
                self.problem("It wasn't saved", reason);
            }
            News::Tick => {}
            News::Exported { file, result } => {
                self.dialog = None;
                match result {
                    Ok(()) => self.notice = Some(format!("Exported {}.", file.name())),
                    Err(Stopped::Cancelled) => self.notice = Some("The export was cancelled.".to_owned()),
                    Err(Stopped::Failed(reason)) => self.problem("It wasn't exported", reason),
                }
            }
        }
    }

    fn settle_before(&mut self, message: &Msg) {
        let goes_on_playing = matches!(
            message,
            Msg::TogglePlay
                | Msg::ToggleLoop
                | Msg::Hover(_)
                | Msg::Scrolled(_)
                | Msg::Pan(_)
                | Msg::Zoom { .. }
                | Msg::ZoomFit
                | Msg::ZoomWhole
                | Msg::News(_)
        );
        if !goes_on_playing {
            self.playing = None;
        }
        let leaves_stroke = matches!(message, Msg::Pointer(_) | Msg::Hover(_) | Msg::News(_) | Msg::Undo);
        if !leaves_stroke {
            self.finish_stroke();
        }
        let leaves_name = matches!(message, Msg::RenameTyped(_) | Msg::RenameCancel | Msg::Hover(_) | Msg::News(_));
        if !leaves_name {
            self.finish_renaming();
        }
    }

    pub fn update(&mut self, message: Msg) {
        self.settle_before(&message);
        match message {
            Msg::Tool(tool) => self.tool = tool,
            Msg::Size(share) => self.set_size(1.0 + (WIDEST - 1.0) * share * share),
            Msg::SizeBy(by) => self.set_size(self.size() + by * (self.size() * 0.1).max(1.0)),
            Msg::Opacity(share) => self.opacity = percent(share).max(0.01),
            Msg::Smoothing(share) => self.smoothing = percent(share),
            Msg::Square { saturation, value } => {
                (self.shade.saturation, self.shade.value) = (saturation, value);
                self.hex = None;
            }
            Msg::Hue(hue) => {
                self.shade.hue = hue.min(0.9999);
                self.hex = None;
            }
            Msg::HexTyped(text) => {
                if let Some(color) = from_hex(&text) {
                    self.shade = self.shade.moved_to(color);
                }
                self.hex = Some(text);
            }
            Msg::HexDone => self.hex = None,
            Msg::Color(color) => {
                self.shade = self.shade.moved_to(color);
                self.hex = None;
            }
            Msg::Pointer(event) => self.pointer(&event),
            Msg::Hover(at) => self.hover = at,
            Msg::Scrolled(event) => self.scrolled(&event),
            Msg::Pan(by) => self.camera.pan(by, self.document.size),
            Msg::Zoom { closer } => {
                let middle = Point::new(self.stage_size.width * 0.5, self.stage_size.height * 0.5);
                let factor = if closer { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
                self.camera.zoom_by(factor, middle, self.stage_size, self.document.size);
            }
            Msg::ZoomFit => self.camera = Camera::fitting(self.stage_size, self.document.size),
            Msg::ZoomWhole => (self.camera.zoom, self.camera.fits) = (1.0, false),
            Msg::Jump(jump) => self.go(match jump {
                Jump::First => 0,
                Jump::Back => self.frame.saturating_sub(1),
                Jump::On => self.frame + 1,
                Jump::Last => usize::MAX,
            }),
            Msg::PickFrame { index, extend } => {
                let from = self.selected_from;
                if index != self.frame || !extend {
                    self.go(index);
                }
                if extend {
                    self.selected_from = from;
                }
            }
            Msg::PressFrame(index) => {
                if index != self.frame {
                    self.go(index);
                }
            }
            Msg::Scrub(share) => {
                let ticks = self.document.ticks();
                self.go(self.document.frame_at_tick(((ticks as f32 * share) as u64).min(ticks - 1)));
            }
            Msg::AddFrame => {
                if self.document.frames.len() < MOST_FRAMES {
                    let at = self.selected().end() + 1;
                    self.edit(None, |document| document.add_frame(at));
                    self.go(at);
                }
            }
            Msg::DuplicateFrames => {
                let copied = self.document.copy_frames(self.selected());
                self.insert(&copied);
            }
            Msg::CopyFrames => self.copy(),
            Msg::CutFrames => {
                self.copy();
                self.delete_frames();
            }
            Msg::PasteFrames => {
                if let Some(copied) = self.copied.clone() {
                    self.insert(&copied);
                }
            }
            Msg::DeleteFrames => self.delete_frames(),
            Msg::ClearDrawing => {
                if !self.document.cell(self.layer, self.frame).is_blank() && self.may_draw() {
                    let size = self.document.size;
                    self.put_drawing(Raster::new(size.width, size.height));
                }
            }
            Msg::HoldBy(by) => {
                let selected = self.selected();
                self.edit(None, |document| {
                    for frame in &mut document.frames[selected] {
                        frame.hold = (i32::from(frame.hold) + by).clamp(1, i32::from(LONGEST_HOLD)) as u16;
                    }
                });
            }
            Msg::DragFrame { id, by } => {
                if let Some(from) = self.document.frames.iter().position(|frame| frame.id == id) {
                    self.move_frame(from, by, Some(Run::DragFrame(id)));
                }
            }
            Msg::MoveFrame(by) => self.move_frame(self.frame, by, None),
            Msg::Dropped => self.history.end_run(),
            Msg::TogglePlay => self.toggle_play(),
            Msg::ToggleLoop => self.looping = !self.looping,
            Msg::Rate(rate) => self.edit(None, |document| document.rate = rate),
            Msg::ToggleOnion => self.onion.on = !self.onion.on,
            Msg::OnionBefore(by) => self.onion.before = stepped(self.onion.before, by),
            Msg::OnionAfter(by) => self.onion.after = stepped(self.onion.after, by),
            Msg::OnionStrength(share) => self.onion.strength = (share * 255.0).round() as u8,
            Msg::PickLayer(id) => self.layer = self.layer_at(id).unwrap_or(self.layer),
            Msg::AddLayer => {
                if self.document.layers.len() < MOST_LAYERS {
                    let at = self.layer + 1;
                    self.edit(None, |document| document.add_layer(at));
                    self.layer = at;
                }
            }
            Msg::DeleteLayer => {
                if self.document.layers.len() > 1 {
                    let at = self.layer;
                    self.edit(None, |document| drop(document.layers.remove(at)));
                    self.layer = at.min(self.document.layers.len() - 1);
                }
            }
            Msg::MoveLayer(by) => self.move_layer(self.layer, by, None),
            Msg::DragLayer { id, by } => {
                if let Some(from) = self.layer_at(id) {
                    self.move_layer(from, by, Some(Run::DragLayer(id)));
                }
            }
            Msg::ToggleVisible(id) => {
                if let Some(at) = self.layer_at(id) {
                    self.edit(None, |document| document.layer_mut(at).visible ^= true);
                }
            }
            Msg::ToggleLocked(id) => {
                if let Some(at) = self.layer_at(id) {
                    self.edit(None, |document| document.layer_mut(at).locked ^= true);
                }
            }
            Msg::LayerOpacity(share) => {
                let (at, opacity) = (self.layer, (share * 255.0).round() as u8);
                let run = Run::LayerOpacity(self.document.layers[at].id);
                self.edit(Some(run), |document| document.layer_mut(at).opacity = opacity);
            }
            Msg::Rename(id) => {
                if let Some(at) = self.layer_at(id) {
                    self.layer = at;
                    self.renaming = Some((id, self.document.layers[at].name.clone()));
                }
            }
            Msg::RenameTyped(text) => {
                if let Some((_, typed)) = &mut self.renaming {
                    *typed = text;
                }
            }
            Msg::RenameDone => {}
            Msg::RenameCancel => self.renaming = None,
            Msg::Undo => {
                if self.stroke.take().is_none()
                    && let Some(step) = self.history.undo(self.step(None, 0))
                {
                    self.restore(step);
                }
            }
            Msg::Redo => {
                if let Some(step) = self.history.redo(self.step(None, 0)) {
                    self.restore(step);
                }
            }
            Msg::New => self.leave_for(Then::New),
            Msg::Open => self.leave_for(Then::Open),
            Msg::OpenFile(file) => self.leave_for(Then::OpenFile(file)),
            Msg::Close => self.leave_for(Then::Close),
            Msg::Save => self.save(self.file.clone()),
            Msg::SaveAs => self.save(None),
            Msg::Export => self.dialog = Some(Dialog::Export { kind: KINDS[0], percent: 100 }),
            Msg::CanvasSize => {
                let document = &self.document;
                self.dialog = Some(Dialog::Canvas(CanvasForm {
                    kept: Some(document.paper),
                    width: document.size.width.to_string(),
                    height: document.size.height.to_string(),
                    anchor: Anchor::default(),
                    paper: Paper::Kept(document.paper),
                    transparent: document.transparent,
                }));
            }
            Msg::Form(form) => self.dialog = Some(Dialog::Canvas(form)),
            Msg::FormDone => self.form_done(),
            Msg::ExportAs { kind, percent } => self.dialog = Some(Dialog::Export { kind, percent }),
            Msg::ExportChosen => {
                if let Some(Dialog::Export { kind, percent }) = self.dialog.take() {
                    let name = format!("{}.{}", self.name(), kind.extension());
                    self.effects.push(Effect::Ask { purpose: Purpose::Export { kind, percent }, name });
                }
            }
            Msg::ExportStop => {
                if let Some(Dialog::Exporting { watch, .. }) = &self.dialog {
                    watch.cancel();
                }
            }
            Msg::CloseDialog => match &self.dialog {
                Some(Dialog::Exporting { .. }) => {}
                _ => self.dialog = None,
            },
            Msg::SaveFirst => {
                if let Some(Dialog::Unsaved(then)) = self.dialog.take() {
                    self.after_saving = Some(then);
                    self.save(self.file.clone());
                }
            }
            Msg::Discard => {
                if let Some(Dialog::Unsaved(then)) = self.dialog.take() {
                    self.proceed(then);
                }
            }
            Msg::News(news) => self.news(news),
        }
    }

    fn set_size(&mut self, size: f32) {
        let size = if size < 10.0 { (size * 2.0).round() * 0.5 } else { size.round() }.clamp(1.0, WIDEST);
        match self.tool {
            Tool::Eraser => self.eraser_size = size,
            _ => self.pen_size = size,
        }
    }

    fn copy(&mut self) {
        let copied = self.document.copy_frames(self.selected());
        let count = copied.len();
        self.notice = Some(if count == 1 { "Copied the frame.".to_owned() } else { format!("Copied {count} frames.") });
        self.copied = Some(copied);
    }

    fn delete_frames(&mut self) {
        let selected = self.selected();
        let first = *selected.start();
        self.edit(None, |document| document.remove_frames(selected));
        self.go(first);
    }

    fn toggle_play(&mut self) {
        if self.playing.take().is_some() || self.document.frames.len() < 2 {
            return;
        }
        // Nothing would show if it began where it ends.
        if !self.looping && self.frame + 1 == self.document.frames.len() {
            self.go(0);
        }
        let playing = Playback::new(&self.document, self.frame, Instant::now());
        self.playing = Some(playing);
        self.effects.push(Effect::Play { started: playing.started, rate: self.document.rate });
    }

    pub fn hex(&self) -> String {
        self.hex.clone().unwrap_or_else(|| to_hex(self.color()))
    }

    pub fn under(&self, corner: Point, size: Size) -> Area {
        let from = self.camera.to_canvas(self.stage_size, corner);
        let to = self.camera.to_canvas(self.stage_size, Point::new(corner.x + size.width, corner.y + size.height));
        Area {
            left: from.x.floor() as i32 - 2,
            top: from.y.floor() as i32 - 2,
            right: to.x.ceil() as i32 + 2,
            bottom: to.y.ceil() as i32 + 2,
        }
    }
}
