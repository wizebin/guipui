use std::io;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use guipui::command::CommandInfo;
use guipui::element::Element;
use guipui::event::{Key, PointerEvent, PointerPhase};
use guipui::file::File;
use guipui::geometry::{Point, Rect, Size};
use guipui::platform::{Platform, Preferences};
use guipui::ui::Ui;
use guipui_widgets::theme::Theme;
use guipui_window::app::Handle;
use guipui_window::dialog::Dialog;
use guipui_window::{Closing, Request};

use crate::disk::{self, Loaded};
use crate::document::{Document, Snapshot};
use crate::find::{Outcome, Search, Way};
use crate::format::{Endian, Format, Stretch};
use crate::highlight::{Highlight, Tint, top_at};
use crate::overview::{self, Slice};
use crate::place::{grouped, read_hex, read_place, size, written};
use crate::rows::{ROW, Rows};
use crate::sample;
use crate::view;

/// How much is searched before saying how far it is.
const STRETCH: u64 = if cfg!(target_arch = "wasm32") { 8 << 20 } else { 128 << 20 };
const SURVEYED_AT_ONCE: u64 = 64;
const MOST_COPIED: u64 = 16 << 20;
const DRAG_WAIT: Duration = Duration::from_millis(40);

#[derive(Clone, Debug)]
pub enum Leaving {
    Close,
    Ask,
    Open(File),
    Sample,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub id: Option<u64>,
    pub name: String,
    pub tint: Tint,
    pub format: Format,
    pub from: String,
    pub to: String,
    pub tried: bool,
}

impl Draft {
    /// The bytes it's for, from the first and last of them, or what's wrong with each.
    pub fn range(&self, length: u64) -> Result<Range<u64>, (Option<&'static str>, Option<&'static str>)> {
        let inside = |words: &str| read_place(words, 0).filter(|at| *at < length).ok_or("Not an offset in this file");
        match (inside(&self.from), inside(&self.to)) {
            (Ok(from), Ok(to)) if from <= to => Ok(from..to + 1),
            (Ok(_), Ok(_)) => Err((None, Some("This comes before the first byte"))),
            (from, to) => Err((from.err(), to.err())),
        }
    }
}

#[derive(Clone)]
pub enum Over {
    Nothing,
    GoTo {
        words: String,
        tried: bool,
    },
    Highlight(Draft),
    Unsaved(Leaving),
    /// Where to paste in a browser, which gives pasted text only to fields.
    Paste(String),
    Palette(Vec<CommandInfo>),
}

#[derive(Clone, Default)]
pub struct Finding {
    pub words: String,
    pub hex: bool,
    pub said: Option<String>,
    /// How far along a search is, while there is one.
    pub done: Option<f32>,
    last: Option<u64>,
}

#[derive(Clone, Default)]
pub struct Survey {
    pub slices: Arc<Vec<Slice>>,
    pub of: u64,
}

#[derive(Clone)]
pub enum Msg {
    Leave(Leaving),
    LeaveAnyway,
    SaveAndLeave,
    Opened(Result<Loaded, String>),
    Save,
    SaveAs,
    #[cfg(not(target_arch = "wasm32"))]
    SaveTo(PathBuf),
    Saved(Result<Option<Loaded>, String>),
    Undo,
    Redo,
    Copy(Option<Format>),
    Paste,
    PasteWords(String),
    PasteNow,
    SelectAll,
    SetFormat(usize, usize),
    SetPerRow(usize),
    SetEndian(usize),
    TogglePanel,
    Resized(Rect),
    Scrolled(Point),
    Pointer(usize, PointerEvent),
    DragOn(u64),
    Entered(usize, bool),
    Pressed(Key),
    Typed(String),
    Map(PointerEvent),
    MapTo(f32),
    Surveyed(u64, Result<Vec<Slice>, String>),
    AskWhere,
    Where(String),
    Go,
    OpenFind,
    CloseFind,
    FindWords(String),
    FindHex(bool),
    Find(Way),
    Searched(u64, Result<Outcome, String>),
    StopFinding,
    NewHighlight,
    EditHighlight(u64),
    DeleteHighlight(u64),
    ShowHighlight(u64),
    NextHighlight(Way),
    Change(Draft),
    KeepHighlight,
    OpenPalette,
    Run(Arc<str>),
    Dismiss,
    System(Preferences),
}

pub struct App {
    pub handle: Handle<Msg>,
    pub theme: Theme,
    pub document: Option<Document>,
    opened: Option<Loaded>,
    config: Option<PathBuf>,
    clipboard: Option<Box<dyn Platform>>,
    /// Words on their way to the clipboard.
    pub copied: Option<Arc<str>>,
    pub highlights: Vec<Highlight>,
    pub formats: [Option<Format>; 2],
    /// None fits as many as there's room for.
    pub per_row: Option<u64>,
    pub endian: Endian,
    pub panel: bool,
    pub room: Size,
    pub rows: Rows,
    pub anchor: u64,
    pub head: u64,
    pub side: usize,
    /// Which side has the focus.
    pub focused: Option<usize>,
    /// The byte whose first hex digit has been typed.
    half: Option<u64>,
    dragged: Option<(usize, Point)>,
    drags: u64,
    /// How far into the view the map was pressed, as a share of the whole file.
    grabbed: f64,
    pub over: Over,
    pub finding: Option<Finding>,
    searches: u64,
    pub survey: Survey,
    surveys: u64,
    pub status: Option<String>,
    pub busy: Option<&'static str>,
    leaving: Option<Leaving>,
}

impl App {
    pub fn new(handle: Handle<Msg>, config: Option<PathBuf>, clipboard: Option<Box<dyn Platform>>) -> App {
        App {
            handle,
            theme: Theme::DARK,
            document: None,
            opened: None,
            config,
            clipboard,
            copied: None,
            highlights: Vec::new(),
            formats: [Some(Format::Hex), Some(Format::Text)],
            per_row: None,
            endian: Endian::Little,
            panel: true,
            room: Size::ZERO,
            rows: Rows::default(),
            anchor: 0,
            head: 0,
            side: 0,
            focused: None,
            half: None,
            dragged: None,
            drags: 0,
            grabbed: 0.0,
            over: Over::Nothing,
            finding: None,
            searches: 0,
            survey: Survey::default(),
            surveys: 0,
            status: None,
            busy: None,
            leaving: None,
        }
    }

    pub fn length(&self) -> u64 {
        self.document.as_ref().map_or(0, Document::length)
    }

    pub fn is_unsaved(&self) -> bool {
        self.document.as_ref().is_some_and(|document| document.changed() > 0)
    }

    /// The bytes that are selected. There's always at least one, unless the file is empty.
    pub fn selection(&self) -> Range<u64> {
        let last = self.anchor.max(self.head) + 1;
        self.anchor.min(self.head)..last.min(self.length())
    }

    pub fn format(&self, side: usize) -> Format {
        self.formats[side].or(self.formats[0]).unwrap_or(Format::Hex)
    }

    /// Room for each byte on a side, enough for every highlight that shows there in its own format.
    pub fn columns(&self, side: usize) -> usize {
        let own = self.format(side).columns();
        if side == 1 {
            return own;
        }
        self.highlights.iter().map(|it| it.format.columns()).fold(own, usize::max)
    }

    pub fn highlights_on(&self, side: usize) -> &[Highlight] {
        if side == 0 { &self.highlights } else { &[] }
    }

    fn fit(&mut self) {
        let columns = [self.columns(0), self.formats[1].map_or(0, |_| self.columns(1))];
        self.rows.fit(self.room, self.length(), self.per_row, columns);
    }

    /// Reads what's in view, and a little either side for values that are only partly in it.
    pub fn stretch(&self) -> Stretch {
        let range = self.rows.in_view();
        let start = range.start.saturating_sub(16);
        let (length, document) = (self.length(), self.document.as_ref());
        let bytes = document.and_then(|document| document.now().bytes(start..range.end + 16).ok()).unwrap_or_default();
        Stretch { start, bytes, length }
    }

    fn say(&mut self, words: impl Into<String>) {
        self.status = Some(words.into());
    }

    fn show(&mut self, loaded: Loaded) {
        let title = format!("{} - Byte explorer", loaded.name);
        self.handle.request(Request::Title(title));
        let words = format!("Opened {}, {}", loaded.name, size(loaded.source.length()));
        self.highlights.clone_from(&loaded.highlights);
        self.document = Some(Document::new(loaded.name.clone(), loaded.path.clone(), loaded.source.clone()));
        self.opened = Some(loaded);
        (self.anchor, self.head, self.half, self.finding) = (0, 0, None, None);
        self.rows = Rows::default();
        self.over = Over::Nothing;
        self.searches += 1;
        self.fit();
        self.begin_survey();
        self.say(words);
    }

    fn begin_survey(&mut self) {
        self.surveys += 1;
        self.survey = Survey { slices: Arc::default(), of: overview::slices(self.length()) };
        self.survey_more();
    }

    fn survey_more(&self) {
        let (from, turn) = (self.survey.slices.len() as u64, self.surveys);
        let (Some(document), true) = (&self.document, from < self.survey.of) else {
            return;
        };
        let (snapshot, to) = (document.now().clone(), (from + SURVEYED_AT_ONCE).min(self.survey.of));
        self.handle.work(move || Msg::Surveyed(turn, overview::survey(&snapshot, from..to).map_err(told)));
    }

    fn leave(&mut self, leaving: Leaving) {
        if self.busy.is_some() {
            return self.say("Wait for the file to be saved first.");
        }
        if self.is_unsaved() {
            self.over = Over::Unsaved(leaving);
        } else {
            self.go_on(leaving);
        }
    }

    fn go_on(&mut self, leaving: Leaving) {
        self.over = Over::Nothing;
        match leaving {
            Leaving::Close => self.handle.request(Request::Close),
            Leaving::Ask => self.ask_for_a_file(),
            Leaving::Open(file) => self.open(file),
            Leaving::Sample => {
                let (bytes, highlights) = sample::sample();
                self.show(Loaded::held(sample::NAME, bytes, highlights));
            }
        }
    }

    fn ask_for_a_file(&self) {
        let (Some(waker), chosen) = (self.handle.waker(), self.handle.clone()) else {
            return;
        };
        Dialog::new().title("Open a file").open(waker, move |file| {
            if let Some(file) = file {
                chosen.send(Msg::Leave(Leaving::Open(file)));
            }
        });
    }

    pub fn open(&mut self, file: File) {
        self.busy = Some("Opening");
        let config = self.config.clone();
        self.handle.work(move || Msg::Opened(disk::open(&file, config.as_deref()).map_err(told)));
    }

    fn save(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        let Some(opened) = self.opened.clone().filter(|opened| opened.path.is_some()) else {
            return self.save_as();
        };
        if !self.is_unsaved() {
            self.say("There's nothing new to save.");
            return self.leave_now();
        }
        let (snapshot, config) = (document.now().clone(), self.config.clone());
        self.busy = Some("Saving");
        self.handle.work(move || Msg::Saved(disk::save(&opened, &snapshot, config.as_deref()).map(Some).map_err(told)));
    }

    #[cfg(target_arch = "wasm32")]
    fn save_as(&mut self) {
        let (Some(document), Some(waker)) = (&self.document, self.handle.waker()) else {
            return;
        };
        let told = self.handle.clone();
        match document.now().bytes(0..document.length()) {
            Ok(bytes) => {
                let kept = Loaded::held(&document.name, bytes.clone(), self.highlights.clone());
                Dialog::new().name(&document.name).save(waker, bytes, move |saved| {
                    told.send(Msg::Saved(match saved {
                        Ok(Some(_)) => Ok(Some(kept)),
                        Ok(None) => Ok(None),
                        Err(problem) => Err(problem.to_string()),
                    }));
                });
            }
            Err(problem) => self.say(format!("That couldn't be saved. {problem}")),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_as(&mut self) {
        let (Some(document), Some(waker), None) = (&self.document, self.handle.waker(), self.busy) else {
            return;
        };
        let chosen = self.handle.clone();
        Dialog::new().title("Save as").name(&document.name).save_place(waker, move |place| {
            chosen.send(place.map_or(Msg::Saved(Ok(None)), Msg::SaveTo));
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_to(&mut self, target: PathBuf) {
        let (Some(document), Some(opened)) = (&self.document, self.opened.clone()) else {
            return;
        };
        if opened.path.as_ref().is_some_and(|path| target.canonicalize().is_ok_and(|target| target == *path)) {
            return self.save();
        }
        let (snapshot, config) = (document.now().clone(), self.config.clone());
        let highlights = self.highlights.clone();
        self.busy = Some("Saving");
        self.handle.work(move || {
            let saved = disk::save_as(&target, &opened, &snapshot, &highlights, config.as_deref());
            Msg::Saved(saved.map(Some).map_err(told))
        });
    }

    fn saved(&mut self, saved: Result<Option<Loaded>, String>) {
        self.busy = None;
        match saved {
            Ok(Some(loaded)) => {
                if let Some(document) = &mut self.document {
                    document.saved(loaded.source.clone());
                    document.name.clone_from(&loaded.name);
                    document.path.clone_from(&loaded.path);
                }
                self.handle.request(Request::Title(format!("{} - Byte explorer", loaded.name)));
                self.say(format!("Saved {}", loaded.name));
                self.opened = Some(loaded);
                self.begin_survey();
                self.leave_now();
            }
            Ok(None) => self.leaving = None,
            Err(problem) => {
                self.leaving = None;
                self.say(format!("Not saved. {problem}"));
            }
        }
    }

    fn leave_now(&mut self) {
        if let Some(leaving) = self.leaving.take() {
            self.go_on(leaving);
        }
    }

    /// Moves to a place, selecting from where the selection began if it `extends`.
    pub fn move_to(&mut self, at: u64, extends: bool) {
        self.head = at.min(self.length().saturating_sub(1));
        if !extends {
            self.anchor = self.head;
        }
        self.half = None;
        self.rows.reveal(self.head);
    }

    pub fn select(&mut self, range: Range<u64>) {
        self.anchor = range.start;
        self.head = range.end.saturating_sub(1).max(range.start).min(self.length().saturating_sub(1));
        self.half = None;
        self.rows.center(range.start);
    }

    fn pressed(&mut self, key: Key, ui: &Ui<Msg>) {
        let held = ui.modifiers();
        let (all, per_row, last) = (held.meta || held.control, self.rows.per_row, self.length().saturating_sub(1));
        let page = self.rows.page() * per_row;
        let row = self.head / per_row * per_row;
        let to = match key {
            Key::Left if all => row,
            Key::Right if all => row + per_row - 1,
            Key::Up if all => 0,
            Key::Down if all => last,
            Key::Left | Key::Backspace => self.head.saturating_sub(1),
            Key::Right => self.head.saturating_add(1),
            Key::Up => self.head.checked_sub(per_row).unwrap_or(self.head),
            Key::Down if self.head + per_row > last => self.head,
            Key::Down => self.head + per_row,
            Key::PageUp => self.head.checked_sub(page).unwrap_or(self.head % per_row),
            Key::PageDown => self.head.saturating_add(page),
            Key::Home if all => 0,
            Key::End if all => last,
            Key::Home => row,
            Key::End => row + per_row - 1,
            Key::Escape => self.head,
            _ => return,
        };
        self.move_to(to, held.shift && key != Key::Backspace && key != Key::Escape);
    }

    fn overwrite(&mut self, start: u64, bytes: &[u8], joins: bool) -> bool {
        if self.busy == Some("Saving") {
            self.say("Wait for the file to be saved first.");
            return false;
        }
        let Some(document) = &mut self.document else {
            return false;
        };
        let done = document.overwrite(start, bytes, joins);
        if let Err(problem) = &done {
            self.say(format!("That part couldn't be read. {problem}"));
        }
        done.is_ok()
    }

    /// The format that typing on this side is in. A highlight in hex or text has its own.
    fn typed_format(&self) -> Option<Format> {
        let own = top_at(self.highlights_on(self.side), self.head).map(|place| self.highlights[place].format);
        own.filter(|format| format.is_typed()).or(Some(self.format(self.side)).filter(|format| format.is_typed()))
    }

    fn typed(&mut self, text: &str) {
        let Some(format) = self.typed_format() else {
            return self.say("Typing works in hex and text. Choose one of those for this side.");
        };
        if self.length() == 0 {
            return;
        }
        if self.anchor != self.head {
            self.head = self.selection().start;
            self.anchor = self.head;
            self.half = None;
        }
        if format == Format::Text {
            let bytes: Vec<u8> = text.chars().filter(|letter| !letter.is_control()).collect::<String>().into_bytes();
            return self.put(&bytes);
        }
        if text.chars().count() > 1 {
            return match read_hex(text) {
                Some(bytes) => self.put(&bytes),
                None => self.say("That isn't bytes in hex, such as 0A FF."),
            };
        }
        if text.trim().is_empty() {
            return;
        }
        let Some(digit) = text.chars().next().and_then(|letter| letter.to_digit(16)) else {
            return self.say("Type 0 to 9 and A to F here.");
        };
        let digit = digit as u8;
        let at = self.head;
        let now = self.document.as_ref().and_then(|document| document.now().bytes(at..at + 1).ok());
        let Some(now) = now.and_then(|bytes| bytes.first().copied()) else {
            return;
        };
        if self.half.take() == Some(at) {
            if self.overwrite(at, &[now & 0xF0 | digit], true) {
                self.move_to(at + 1, false);
            }
        } else if self.overwrite(at, &[digit << 4 | now & 0x0F], false) {
            self.rows.reveal(at);
            self.half = Some(at);
        }
    }

    fn put(&mut self, bytes: &[u8]) {
        let at = self.head;
        if !bytes.is_empty() && self.overwrite(at, bytes, false) {
            self.move_to(at.saturating_add(bytes.len() as u64), false);
        }
    }

    pub fn is_half_typed(&self) -> bool {
        self.half.is_some()
    }

    fn step_back(&mut self, forward: bool) {
        if self.busy == Some("Saving") {
            return;
        }
        let Some(document) = &mut self.document else {
            return;
        };
        match if forward { document.redo() } else { document.undo() } {
            Ok(Some(range)) => {
                self.half = None;
                (self.anchor, self.head) = (range.start, range.end - 1);
                self.rows.reveal(range.start);
            }
            Ok(None) => {}
            Err(problem) => self.say(format!("That part couldn't be read. {problem}")),
        }
    }

    fn copy(&mut self, format: Option<Format>, ui: &mut Ui<Msg>) {
        let (range, format) = (self.selection(), format.unwrap_or(self.format(self.side)));
        if range.end - range.start > MOST_COPIED {
            return self.say(format!("That's too much to copy. The most is {}.", size(MOST_COPIED)));
        }
        let Some(document) = &self.document else {
            return;
        };
        match document.now().bytes(range) {
            Ok(bytes) => {
                self.copied = Some(format.many(&bytes).into());
                ui.set_root(view::page(self));
                ui.choose_command(view::COPY_NOW);
                self.copied = None;
                self.say(format!("Copied {} as {}", size(bytes.len() as u64), format.title()));
            }
            Err(problem) => self.say(format!("Not copied. {problem}")),
        }
    }

    fn paste(&mut self) {
        let Some(clipboard) = &mut self.clipboard else {
            self.over = Over::Paste(String::new());
            return;
        };
        match clipboard.read_clipboard() {
            Some(text) => self.typed(&text),
            None => self.say("There's no text to paste."),
        }
    }

    fn follow(&mut self, side: usize, event: &PointerEvent) {
        match event.phase {
            PointerPhase::Down => {
                self.side = side;
                self.drags += 1;
                self.half = None;
                let at = self.place_under(side, event.local);
                self.head = at;
                if event.clicks == 2 {
                    let whole = self.value_at(side, at);
                    (self.anchor, self.head) = (whole.start, whole.end - 1);
                } else if !event.modifiers.shift {
                    self.anchor = at;
                }
                self.dragged = (event.clicks < 2).then_some((side, event.local));
            }
            PointerPhase::Move if self.dragged.is_some() => {
                self.dragged = Some((side, event.local));
                self.head = self.place_under(side, event.local);
                if self.rows.beyond(event.local.y) != 0.0 {
                    self.drags += 1;
                    self.drag_on(self.drags);
                }
            }
            PointerPhase::Move => {}
            PointerPhase::Up => self.dragged = None,
        }
    }

    /// Scrolls for as long as a drag is held above or below what's shown.
    fn drag_on(&mut self, turn: u64) {
        let Some((side, local)) = self.dragged.filter(|_| turn == self.drags) else {
            return;
        };
        let beyond = self.rows.beyond(local.y);
        if beyond != 0.0 {
            self.rows.scroll(beyond * 0.5);
            self.head = self.place_under(side, local);
            self.handle.send_after(DRAG_WAIT, Msg::DragOn(turn));
        }
    }

    fn place_under(&self, side: usize, local: Point) -> u64 {
        self.rows.under(local, self.columns(side))
    }

    fn value_at(&self, side: usize, at: u64) -> Range<u64> {
        let highlight = top_at(self.highlights_on(side), at).map(|place| &self.highlights[place]);
        let (first, limit) = highlight.map_or((0, self.length()), |it| (it.start, it.end.min(self.length())));
        let unit = highlight.map_or(self.format(side), |it| it.format).unit() as u64;
        let start = first + (at - first) / unit * unit;
        start..(start + unit).min(limit).max(start + 1)
    }

    fn map(&mut self, event: &PointerEvent) {
        let height = event.size.height.max(1.0);
        let share = f64::from(event.local.y / height);
        if event.phase == PointerPhase::Down {
            let (top, tall) = self.rows.band(height);
            let inside = (top..top + tall).contains(&event.local.y);
            self.grabbed = if inside { share - self.rows.top_share() } else { self.rows.view_share() / 2.0 };
        }
        if event.phase != PointerPhase::Up {
            self.rows.start_at(share - self.grabbed);
        }
    }

    fn go(&mut self) {
        let Over::GoTo { words, tried } = &mut self.over else {
            return;
        };
        match read_place(words, self.head).filter(|at| *at < self.document.as_ref().map_or(0, Document::length)) {
            Some(at) => {
                self.over = Over::Nothing;
                self.select(at..at + 1);
                self.say(format!("At {}", written(at)));
            }
            None => *tried = true,
        }
    }

    fn find(&mut self, way: Way) {
        let (here, length) = (self.selection().start, self.length());
        let Some(document) = &self.document else {
            return;
        };
        let snapshot = document.now().clone();
        let Some(finding) = &mut self.finding else {
            self.finding = Some(Finding::default());
            return;
        };
        let pattern = if finding.hex { read_hex(&finding.words) } else { Some(finding.words.clone().into_bytes()) };
        let Some(pattern) = pattern.filter(|pattern| !pattern.is_empty()) else {
            let words = if finding.hex { "Type bytes in hex, such as 0A FF" } else { "Type something to find" };
            finding.said = Some(words.to_owned());
            return;
        };
        let from = here + u64::from(way == Way::Next && finding.last == Some(here));
        match Search::new(pattern, way, from, length) {
            Some(search) => {
                finding.said = None;
                finding.done = Some(0.0);
                self.searches += 1;
                self.search(search, snapshot);
            }
            None => finding.said = Some("Not found".to_owned()),
        }
    }

    fn search(&self, search: Search, snapshot: Snapshot) {
        let turn = self.searches;
        self.handle.work(move || Msg::Searched(turn, search.step(&snapshot, STRETCH).map_err(told)));
    }

    fn searched(&mut self, outcome: Result<Outcome, String>) {
        let (Some(finding), Some(document)) = (&mut self.finding, &self.document) else {
            return;
        };
        finding.done = None;
        match outcome {
            Ok(Outcome::Found(at)) => {
                finding.last = Some(at);
                let words = if finding.hex { read_hex(&finding.words) } else { None };
                let long = words.map_or(finding.words.len(), |bytes| bytes.len()) as u64;
                finding.said = Some(format!("Found at {}", written(at)));
                self.select(at..at + long);
            }
            Ok(Outcome::Missing) => finding.said = Some("Not found".to_owned()),
            Ok(Outcome::More(search)) => {
                finding.done = Some(search.done());
                let snapshot = document.now().clone();
                self.search(search, snapshot);
            }
            Err(problem) => finding.said = Some(problem),
        }
    }

    fn stop_finding(&mut self) {
        self.searches += 1;
        if let Some(finding) = &mut self.finding {
            finding.done = None;
        }
    }

    fn highlight(&self, id: u64) -> Option<&Highlight> {
        self.highlights.iter().find(|it| it.id == id)
    }

    fn keep_highlights(&mut self) {
        self.fit();
        let path = self.document.as_ref().and_then(|document| document.path.clone());
        if let (Some(config), Some(path)) = (&self.config, path)
            && let Err(problem) = disk::keep(config, &path, &self.highlights)
        {
            self.say(format!("The highlights couldn't be remembered. {problem}"));
        }
    }

    fn keep_highlight(&mut self) {
        let length = self.length();
        let Over::Highlight(draft) = &mut self.over else {
            return;
        };
        let Ok(range) = draft.range(length) else {
            draft.tried = true;
            return;
        };
        let next = self.highlights.iter().map(|it| it.id).max().unwrap_or(0) + 1;
        let (start, end, tint, format) = (range.start, range.end, draft.tint, draft.format);
        let name = match draft.name.trim() {
            "" => format!("{} at {}", tint.title(), written(start)),
            name => name.to_owned(),
        };
        let made = Highlight { id: draft.id.unwrap_or(next), start, end, tint, format, name };
        self.say(format!("Highlighted {} as {}", size(end - start), made.name));
        match self.highlights.iter_mut().find(|it| it.id == made.id) {
            Some(old) => *old = made,
            None => self.highlights.push(made),
        }
        self.over = Over::Nothing;
        self.keep_highlights();
    }

    fn new_draft(&self) -> Draft {
        let range = self.selection();
        let used = |tint: &Tint| self.highlights.iter().filter(|it| it.tint == *tint).count();
        Draft {
            id: None,
            name: String::new(),
            tint: Tint::ALL.into_iter().min_by_key(used).unwrap_or(Tint::Blue),
            format: self.format(0),
            from: written(range.start),
            to: written(range.end.saturating_sub(1)),
            tried: false,
        }
    }

    fn next_highlight(&mut self, way: Way) {
        let here = self.selection().start;
        let next = match way {
            Way::Next => self.highlights.iter().min_by_key(|it| (it.start <= here, it.start)),
            Way::Previous => self.highlights.iter().max_by_key(|it| (it.start < here, it.start)),
        };
        if let Some(id) = next.map(|it| it.id) {
            self.show_highlight(id);
        }
    }

    fn show_highlight(&mut self, id: u64) {
        if let Some((range, name)) = self.highlight(id).map(|it| (it.start..it.end, it.name.clone())) {
            self.select(range);
            self.say(name);
        }
    }

    pub fn take(&mut self, message: Msg, ui: &mut Ui<Msg>) {
        match message {
            Msg::Leave(leaving) => {
                self.leave(leaving);
                if self.busy.is_none() && self.document.is_some() {
                    self.back_to_bytes(ui);
                }
            }
            Msg::LeaveAnyway | Msg::SaveAndLeave => {
                let Over::Unsaved(leaving) = std::mem::replace(&mut self.over, Over::Nothing) else {
                    return;
                };
                if matches!(message, Msg::LeaveAnyway) {
                    return self.go_on(leaving);
                }
                self.leaving = Some(leaving);
                self.save();
            }
            Msg::Opened(opened) => {
                self.busy = None;
                match opened {
                    Ok(loaded) => {
                        self.show(loaded);
                        ui.set_root(view::page(self));
                        ui.focus_key(view::SIDE_KEYS[0]);
                    }
                    Err(problem) => self.say(format!("That couldn't be opened. {problem}")),
                }
            }
            Msg::Save => self.save(),
            Msg::SaveAs => self.save_as(),
            #[cfg(not(target_arch = "wasm32"))]
            Msg::SaveTo(target) => self.save_to(target),
            Msg::Saved(saved) => self.saved(saved),
            Msg::Undo => self.step_back(false),
            Msg::Redo => self.step_back(true),
            Msg::Copy(format) => self.copy(format, ui),
            Msg::Paste => self.paste(),
            Msg::PasteWords(words) => self.over = Over::Paste(words),
            Msg::PasteNow => {
                if let Over::Paste(words) = std::mem::replace(&mut self.over, Over::Nothing) {
                    self.typed(&words);
                }
                self.back_to_bytes(ui);
            }
            Msg::SelectAll => (self.anchor, self.head) = (0, self.length().saturating_sub(1)),
            Msg::SetFormat(side, place) => {
                self.formats[side] =
                    if side == 0 { Some(Format::at(place)) } else { place.checked_sub(1).map(Format::at) };
                self.fit();
            }
            Msg::SetPerRow(place) => {
                self.per_row = place.checked_sub(1).and_then(|place| view::PER_ROW.get(place)).copied();
                self.fit();
            }
            Msg::SetEndian(place) => self.endian = if place == 0 { Endian::Little } else { Endian::Big },
            Msg::TogglePanel => self.panel = !self.panel,
            Msg::Resized(rect) => {
                self.room = rect.size();
                self.fit();
            }
            Msg::Scrolled(by) => {
                self.rows.scroll(by.y);
                self.rows.slide(by.x);
            }
            Msg::Pointer(side, event) => {
                self.follow(side, &event);
                // The focus would otherwise come only on letting go, and not at all if that's outside.
                if event.phase == PointerPhase::Down {
                    ui.focus_key(view::SIDE_KEYS[side]);
                }
            }
            Msg::DragOn(turn) => self.drag_on(turn),
            Msg::Entered(side, true) => (self.side, self.focused, self.half) = (side, Some(side), None),
            Msg::Entered(side, false) if self.focused == Some(side) => self.focused = None,
            Msg::Entered(..) => {}
            Msg::Pressed(key) => self.pressed(key, ui),
            Msg::Typed(text) => self.typed(&text),
            Msg::Map(event) => self.map(&event),
            Msg::MapTo(percent) => self.rows.scroll_to(f64::from(percent) / 100.0),
            Msg::Surveyed(turn, slices) if turn == self.surveys => match slices {
                Ok(more) => {
                    Arc::make_mut(&mut self.survey.slices).extend(more);
                    self.survey_more();
                }
                Err(problem) => self.say(format!("Part of the file couldn't be read. {problem}")),
            },
            Msg::Surveyed(..) => {}
            Msg::AskWhere => self.over = Over::GoTo { words: String::new(), tried: false },
            Msg::Where(words) => self.over = Over::GoTo { words, tried: false },
            Msg::Go => {
                self.go();
                ui.focus_key("where");
                self.back_to_bytes(ui);
            }
            Msg::OpenFind => {
                self.finding.get_or_insert_default();
                ui.set_root(view::page(self));
                ui.focus_key("find");
            }
            Msg::CloseFind => {
                self.stop_finding();
                self.finding = None;
                self.back_to_bytes(ui);
            }
            Msg::FindWords(words) => {
                self.stop_finding();
                if let Some(finding) = &mut self.finding {
                    (finding.words, finding.said, finding.last) = (words, None, None);
                }
            }
            Msg::FindHex(hex) => {
                self.stop_finding();
                if let Some(finding) = &mut self.finding {
                    (finding.hex, finding.said, finding.last) = (hex, None, None);
                }
            }
            Msg::Find(way) => self.find(way),
            Msg::Searched(turn, outcome) if turn == self.searches => self.searched(outcome),
            Msg::Searched(..) => {}
            Msg::StopFinding => {
                self.stop_finding();
                if let Some(finding) = &mut self.finding {
                    finding.said = Some("Stopped".to_owned());
                }
            }
            Msg::NewHighlight => {
                if self.length() > 0 {
                    self.over = Over::Highlight(self.new_draft());
                }
            }
            Msg::EditHighlight(id) => {
                let draft = self.highlight(id).map(|it| Draft {
                    id: Some(id),
                    name: it.name.clone(),
                    tint: it.tint,
                    format: it.format,
                    from: written(it.start),
                    to: written(it.end - 1),
                    tried: false,
                });
                self.over = draft.map_or(Over::Nothing, Over::Highlight);
            }
            Msg::DeleteHighlight(id) => {
                if let Some(name) = self.highlight(id).map(|it| it.name.clone()) {
                    self.highlights.retain(|it| it.id != id);
                    self.say(format!("Deleted the highlight {name}"));
                    self.keep_highlights();
                }
            }
            Msg::ShowHighlight(id) => self.show_highlight(id),
            Msg::NextHighlight(way) => self.next_highlight(way),
            Msg::Change(draft) => self.over = Over::Highlight(draft),
            Msg::KeepHighlight => {
                self.keep_highlight();
                if let Over::Highlight(draft) = &self.over
                    && let Err((from, _)) = draft.range(self.length())
                {
                    ui.focus_key(if from.is_some() { "from" } else { "to" });
                }
                self.back_to_bytes(ui);
            }
            Msg::OpenPalette => self.over = Over::Palette(ui.commands()),
            Msg::Run(name) => {
                self.over = Over::Nothing;
                ui.set_root(view::page(self));
                for message in ui.choose_command(&name).messages {
                    self.take(message, ui);
                }
            }
            Msg::Dismiss => self.over = Over::Nothing,
            Msg::System(preferences) => self.theme = Theme::of(&preferences),
        }
    }

    fn back_to_bytes(&self, ui: &mut Ui<Msg>) {
        if matches!(self.over, Over::Nothing) {
            ui.set_root(view::page(self));
            ui.focus_key(view::SIDE_KEYS[self.side]);
        }
    }

    pub fn told_selection(&self) -> String {
        let range = self.selection();
        let count = range.end.saturating_sub(range.start);
        match count {
            0 => "Nothing here".to_owned(),
            1 => format!("Offset {} ({})", written(range.start), grouped(range.start)),
            _ => format!("{} to {}, {} bytes", written(range.start), written(range.end - 1), grouped(count)),
        }
    }

    pub fn is_whole_in_view(&self) -> bool {
        self.rows.in_view() == (0..self.length())
    }

    pub fn body_height(&self) -> f32 {
        self.room.height.max(ROW)
    }
}

fn told(problem: io::Error) -> String {
    problem.to_string()
}

impl guipui_window::app::App for App {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        view::page(self)
    }

    fn update(&mut self, message: Msg, ui: &mut Ui<Msg>) {
        self.take(message, ui);
    }

    fn dropped(&mut self, file: File, _ui: &mut Ui<Msg>) {
        self.leave(Leaving::Open(file));
    }

    fn close_requested(&mut self, _why: Closing, _ui: &mut Ui<Msg>) -> bool {
        if self.is_unsaved() || self.busy.is_some() {
            self.leave(Leaving::Close);
            return false;
        }
        true
    }

    fn preferences(&mut self, preferences: &Preferences) -> Option<Msg> {
        Some(Msg::System(*preferences))
    }
}

#[cfg(test)]
mod tests;
