use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use guipui::event::Shortcut;
use guipui::geometry::{Point, Rect, Size};
use guipui::keymap::Keymap;

use crate::capture::{Capture, Target, WindowInfo};
use crate::display::{Display, PixelRect, locate_icon, place_bar, primary};
use crate::files::{Saved, Thumb, is_gif};
use crate::recorder::Plan;
use crate::selection::{Edge, Grip, Selection};
use crate::settings::Settings;
use crate::shortcuts::Quick;

pub const PANEL: Size = Size::new(348.0, 650.0);
pub const COUNTDOWN: Size = Size::new(320.0, 60.0);
pub const BAR: Size = Size::new(300.0, 48.0);
const PANEL_ROOM: f32 = 64.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Gif,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    Shoot(Target),
    Record(Plan),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    NoPermission,
    Problem(String),
    Done(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Hidden,
    Panel,
    Picking,
    Select { display: usize, selection: Selection },
    Windows { display: usize, windows: Vec<WindowInfo>, lit: Option<u32> },
    Countdown { left: f32, job: Job },
    Working,
    Recording { display: usize, plan: Plan, elapsed: Duration },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Hidden,
    Away,
    Small { display: usize, corner: Point, size: Size, focus: bool },
    Cover { display: usize },
}

#[derive(Clone)]
pub enum Msg {
    Tray(Option<Rect>),
    Quick(Quick),
    Blurred,
    Close,
    Quit,
    Kind(Kind),
    Delay(u32),
    Rate(u32),
    Limit(u32),
    Full(bool),
    Light(bool),
    Area,
    Window,
    Display(u32),
    Everything,
    NextDisplay,
    Grab(usize, Grip, Point),
    Drag(Point),
    Release(Point),
    EdgeFocus(Edge, bool),
    Nudge(i32, i32),
    Grow(i32, i32),
    Confirm,
    Lit(u32, bool),
    Chosen(u32),
    Cancel,
    Tick { run: u64, elapsed: Duration },
    Now,
    Shot(Result<Saved, String>),
    Progress(Duration),
    Stop,
    Discard,
    Recorded(Result<Option<Saved>, String>),
    Loaded(PathBuf, Option<Thumb>),
    Show(PathBuf),
    Copy,
    Reveal,
    ChooseFolder,
    Picked(Option<PathBuf>),
    SystemFolder,
    AskPermission,
    OpenPermission,
    Dismiss,
    Shortcuts(bool),
    Remap(Keymap),
    Unheard(Vec<(Quick, String)>),
    Told(Result<String, String>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    StartClock(u64),
    StopClock,
    Shoot(Target),
    Record(Plan),
    StopRecording,
    DiscardRecording,
    Save,
    Load(Vec<PathBuf>),
    Copy(PathBuf),
    Reveal(PathBuf),
    PickFolder(PathBuf),
    AskPermission,
    OpenPermission,
    Quit,
}

pub struct App {
    pub capture: Arc<dyn Capture>,
    pub displays: Vec<Display>,
    pub settings: Settings,
    pub system_folder: PathBuf,
    pub home: Option<PathBuf>,
    pub kind: Kind,
    pub stage: Stage,
    pub notice: Option<Notice>,
    pub thumbs: HashMap<PathBuf, Thumb>,
    pub shown: Option<PathBuf>,
    pub finishing: bool,
    pub has_tray: bool,
    pub keymap: Keymap,
    pub shortcuts_open: bool,
    pub unheard: Vec<(Quick, String)>,
    pub icon: Option<Rect>,
    /// Whether it's a page, with a made-up desktop and no files but those it holds.
    pub in_page: bool,
    quitting: bool,
    on: usize,
    run: u64,
    edge: Option<Edge>,
    quick: bool,
}

impl App {
    pub fn new(capture: Arc<dyn Capture>, settings: Settings, system_folder: PathBuf) -> App {
        let displays = capture.displays();
        App {
            on: primary(&displays),
            shown: settings.recent.first().cloned(),
            capture,
            displays,
            keymap: Keymap::parse(&settings.shortcuts),
            shortcuts_open: false,
            unheard: Vec::new(),
            settings,
            system_folder,
            home: None,
            kind: Kind::Picture,
            stage: Stage::Hidden,
            notice: None,
            thumbs: HashMap::new(),
            finishing: false,
            has_tray: true,
            icon: None,
            in_page: false,
            quitting: false,
            run: 0,
            edge: None,
            quick: false,
        }
    }

    pub fn start(&self) -> Vec<Effect> {
        vec![Effect::Load(self.settings.recent.clone())]
    }

    pub fn folder(&self) -> PathBuf {
        self.settings.folder.clone().unwrap_or_else(|| self.system_folder.clone())
    }

    pub fn shown_thumb(&self) -> Option<(&PathBuf, &Thumb)> {
        let path = self.shown.as_ref()?;
        Some((path, self.thumbs.get(path)?))
    }

    pub fn windows_on(&self, display: usize) -> Vec<(&WindowInfo, Rect)> {
        let Stage::Windows { windows, .. } = &self.stage else { return Vec::new() };
        let Some(display) = self.displays.get(display) else { return Vec::new() };
        let size = display.logical();
        let whole = Rect::new(0.0, 0.0, size.width, size.height);
        let here = windows.iter().map(|window| (window, display.local(&window.bounds).intersect(&whole)));
        here.filter(|(_, rect)| !rect.is_empty()).collect()
    }

    pub fn tray_words(&self) -> Option<String> {
        match &self.stage {
            Stage::Countdown { left, .. } => Some(format!("{}", left.ceil())),
            Stage::Recording { elapsed, .. } => Some(clock(*elapsed)),
            _ => None,
        }
    }

    pub fn placement(&self) -> Placement {
        match &self.stage {
            Stage::Hidden | Stage::Working => Placement::Hidden,
            Stage::Picking => Placement::Away,
            Stage::Panel => self.panel_place(),
            Stage::Select { display, .. } | Stage::Windows { display, .. } => Placement::Cover { display: *display },
            Stage::Countdown { .. } => self.top_place(COUNTDOWN),
            Stage::Recording { display, plan, .. } => match place_bar(&self.displays, *display, &plan.area, BAR) {
                Some((display, corner)) => Placement::Small { display, corner, size: BAR, focus: false },
                None => Placement::Hidden,
            },
        }
    }

    fn top_place(&self, size: Size) -> Placement {
        let corner = self.displays.get(self.on).map_or(Point::ZERO, |display| display.place_top(size));
        Placement::Small { display: self.on, corner, size, focus: false }
    }

    fn panel_place(&self) -> Placement {
        let Some(display) = self.displays.get(self.on) else { return self.top_place(PANEL) };
        let size = Size::new(PANEL.width, PANEL.height.min(display.logical().height - PANEL_ROOM));
        let icon = self.icon.and_then(|icon| locate_icon(&self.displays, &icon));
        let corner = match icon {
            Some((_, icon)) => display.place_by_icon(&icon, size),
            None => display.place_top(size),
        };
        Placement::Small { display: self.on, corner, size, focus: true }
    }

    pub fn shortcuts(&self) -> Vec<(Quick, Shortcut)> {
        Quick::ALL.into_iter().filter_map(|quick| Some((quick, quick.shortcut(&self.keymap)?))).collect()
    }

    fn quick(&mut self, quick: Quick) -> Vec<Effect> {
        match self.stage {
            Stage::Hidden | Stage::Panel if !self.finishing => {}
            Stage::Recording { .. } => return self.update(Msg::Stop),
            Stage::Select { .. } | Stage::Windows { .. } | Stage::Countdown { .. } => return self.cancel(),
            _ => return Vec::new(),
        }
        let begun_in_panel = self.stage == Stage::Panel;
        self.open_panel();
        self.quick = !begun_in_panel;
        self.kind = if quick == Quick::Gif { Kind::Gif } else { Kind::Picture };
        let effects = self.update(match quick {
            Quick::Area | Quick::Gif => Msg::Area,
            Quick::Window => Msg::Window,
            Quick::Everything => Msg::Everything,
        });
        self.quick &= self.stage != Stage::Panel;
        effects
    }

    fn open_panel(&mut self) {
        self.quick = false;
        self.shortcuts_open = false;
        self.displays = self.capture.displays();
        let found = self.icon.and_then(|icon| locate_icon(&self.displays, &icon));
        self.on = found.map_or(primary(&self.displays), |(display, _)| display);
        self.stage = Stage::Panel;
    }

    fn allowed(&mut self) -> bool {
        let allowed = self.capture.allowed();
        self.notice = (!allowed).then_some(Notice::NoPermission);
        if !allowed {
            self.stage = Stage::Panel;
        }
        allowed
    }

    fn select_on(&mut self, display: usize) {
        if let Some(found) = self.displays.get(display) {
            self.edge = None;
            self.stage = Stage::Select { display, selection: Selection::new(found.logical(), found.scale) };
        }
    }

    fn begin(&mut self, job: Job) -> Vec<Effect> {
        if self.settings.delay == 0 {
            return self.launch(job);
        }
        self.run += 1;
        self.stage = Stage::Countdown { left: self.settings.delay as f32, job };
        vec![Effect::StartClock(self.run)]
    }

    fn launch(&mut self, job: Job) -> Vec<Effect> {
        match job {
            Job::Shoot(target) => {
                self.stage = Stage::Working;
                vec![Effect::StopClock, Effect::Shoot(target)]
            }
            Job::Record(plan) => {
                let display = self.displays.iter().position(|display| display.id == plan.display).unwrap_or(self.on);
                self.stage = Stage::Recording { display, plan, elapsed: Duration::ZERO };
                vec![Effect::StopClock, Effect::Record(plan)]
            }
        }
    }

    fn shoot(&mut self, target: Target) -> Vec<Effect> {
        if !self.free() || !self.allowed() {
            return Vec::new();
        }
        self.begin(Job::Shoot(target))
    }

    fn free(&self) -> bool {
        self.stage == Stage::Panel && !self.finishing
    }

    fn cancel(&mut self) -> Vec<Effect> {
        match self.stage {
            Stage::Select { .. } | Stage::Windows { .. } | Stage::Countdown { .. } => {
                self.stage = if self.quick { Stage::Hidden } else { Stage::Panel };
                vec![Effect::StopClock]
            }
            _ => Vec::new(),
        }
    }

    fn close(&mut self) -> Vec<Effect> {
        if !self.has_tray {
            return vec![Effect::Quit];
        }
        self.notice = None;
        self.stage = Stage::Hidden;
        Vec::new()
    }

    fn keep(&mut self, saved: Saved) -> Vec<Effect> {
        self.settings.remember(saved.path.clone());
        self.shown = Some(saved.path.clone());
        self.thumbs.insert(saved.path, saved.thumb);
        self.thumbs.retain(|path, _| self.settings.recent.contains(path));
        self.notice = None;
        vec![Effect::Save]
    }

    fn confirm(&mut self) -> Vec<Effect> {
        let Stage::Select { display, selection } = &self.stage else { return Vec::new() };
        let Some((display, area)) = self.displays.get(*display).zip(selection.area()) else { return Vec::new() };
        let pixels = display.pixels_of(&area);
        if pixels.width == 0 || pixels.height == 0 {
            return Vec::new();
        }
        let job = match self.kind {
            Kind::Picture => Job::Shoot(Target::Area { display: display.id, area: pixels }),
            Kind::Gif => Job::Record(self.plan(display, pixels)),
        };
        self.begin(job)
    }

    fn plan(&self, display: &Display, area: PixelRect) -> Plan {
        Plan {
            display: display.id,
            area,
            scale: display.scale,
            fps: self.settings.rate,
            limit: Duration::from_secs(u64::from(self.settings.limit)),
            full: self.settings.full,
        }
    }

    fn selecting(&mut self, change: impl FnOnce(&mut Selection)) -> Vec<Effect> {
        if let Stage::Select { selection, .. } = &mut self.stage {
            change(selection);
        }
        Vec::new()
    }

    fn set(&mut self, change: impl FnOnce(&mut Settings)) -> Vec<Effect> {
        change(&mut self.settings);
        vec![Effect::Save]
    }

    fn tray(&mut self, icon: Option<Rect>) -> Vec<Effect> {
        self.icon = icon.or(self.icon);
        match self.stage {
            Stage::Hidden => self.open_panel(),
            Stage::Panel => return self.close(),
            Stage::Select { .. } | Stage::Windows { .. } | Stage::Countdown { .. } => return self.cancel(),
            Stage::Recording { .. } => return self.update(Msg::Stop),
            Stage::Working | Stage::Picking => {}
        }
        Vec::new()
    }

    pub fn update(&mut self, message: Msg) -> Vec<Effect> {
        match message {
            Msg::Tray(icon) => return self.tray(icon),
            Msg::Quick(quick) => return self.quick(quick),
            Msg::Blurred if self.stage == Stage::Panel && self.has_tray => return self.close(),
            Msg::Blurred => {}
            Msg::Close => return self.close(),
            Msg::Quit if self.finishing => self.quitting = true,
            Msg::Quit => return vec![Effect::Quit],
            Msg::Kind(kind) => self.kind = kind,
            Msg::Delay(seconds) => return self.set(|settings| settings.delay = seconds),
            Msg::Rate(rate) => return self.set(|settings| settings.rate = rate),
            Msg::Limit(seconds) => return self.set(|settings| settings.limit = seconds),
            Msg::Full(full) => return self.set(|settings| settings.full = full),
            Msg::Light(light) => return self.set(|settings| settings.light = light),
            Msg::Area if self.free() && self.allowed() => self.select_on(self.on),
            Msg::Window if self.free() && self.allowed() => match self.capture.windows() {
                Ok(windows) => self.stage = Stage::Windows { display: self.on, windows, lit: None },
                Err(fault) => self.notice = Some(Notice::Problem(fault.to_string())),
            },
            Msg::Area | Msg::Window => {}
            Msg::Display(id) => return self.shoot(Target::Display(id)),
            Msg::Everything => return self.shoot(Target::Everything),
            Msg::NextDisplay => {
                let count = self.displays.len().max(1);
                match &mut self.stage {
                    Stage::Select { display, .. } => {
                        let next = (*display + 1) % count;
                        self.select_on(next);
                    }
                    Stage::Windows { display, lit, .. } => (*display, *lit) = ((*display + 1) % count, None),
                    _ => {}
                }
            }
            Msg::Grab(on, grip, at) => {
                if matches!(self.stage, Stage::Select { display, .. } if display != on) {
                    self.select_on(on);
                }
                return self.selecting(|selection| selection.grab(grip, at));
            }
            Msg::Drag(at) => return self.selecting(|selection| selection.drag(at)),
            Msg::Release(at) => return self.selecting(|selection| selection.release(at)),
            Msg::EdgeFocus(edge, true) => self.edge = Some(edge),
            Msg::EdgeFocus(edge, false) => self.edge = self.edge.filter(|focused| *focused != edge),
            Msg::Nudge(across, down) => {
                let edge = self.edge;
                return self.selecting(|selection| selection.nudge(edge, across, down));
            }
            Msg::Grow(across, down) => {
                let edge = if across == 0 { Edge::Bottom } else { Edge::Right };
                return self.selecting(|selection| selection.nudge(Some(edge), across, down));
            }
            Msg::Confirm => return self.confirm(),
            Msg::Lit(id, over) => {
                if let Stage::Windows { lit, .. } = &mut self.stage {
                    *lit = if over { Some(id) } else { lit.filter(|known| *known != id) };
                }
            }
            Msg::Chosen(id) if matches!(self.stage, Stage::Windows { .. }) => {
                return self.begin(Job::Shoot(Target::Window(id)));
            }
            Msg::Chosen(_) => {}
            Msg::Cancel => return self.cancel(),
            Msg::Tick { run, elapsed } => {
                let total = self.settings.delay as f32;
                if let Stage::Countdown { left, job } = &mut self.stage
                    && run == self.run
                {
                    *left = total - elapsed.as_secs_f32();
                    let job = *job;
                    if *left <= 0.0 {
                        return self.launch(job);
                    }
                }
            }
            Msg::Now => {
                if let Stage::Countdown { job, .. } = self.stage {
                    return self.launch(job);
                }
            }
            Msg::Shot(result) => {
                self.open_panel();
                match result {
                    Ok(saved) => return self.keep(saved),
                    Err(why) => self.notice = Some(Notice::Problem(why)),
                }
            }
            Msg::Progress(now) => {
                if let Stage::Recording { elapsed, .. } = &mut self.stage {
                    *elapsed = now;
                }
            }
            Msg::Stop if matches!(self.stage, Stage::Recording { .. }) => {
                self.finishing = true;
                self.open_panel();
                return vec![Effect::StopRecording];
            }
            Msg::Discard if matches!(self.stage, Stage::Recording { .. }) => {
                self.finishing = true;
                self.open_panel();
                return vec![Effect::DiscardRecording];
            }
            Msg::Stop | Msg::Discard => {}
            Msg::Recorded(result) => {
                self.finishing = false;
                if matches!(self.stage, Stage::Recording { .. }) {
                    self.open_panel();
                }
                let last = self.quitting.then_some(Effect::Quit);
                match result {
                    Ok(Some(saved)) => return self.keep(saved).into_iter().chain(last).collect(),
                    Ok(None) => self.notice = Some(Notice::Done("The recording was thrown away.".to_owned())),
                    Err(why) => self.notice = Some(Notice::Problem(why)),
                }
                return last.into_iter().collect();
            }
            Msg::Loaded(path, Some(thumb)) => {
                self.thumbs.insert(path, thumb);
            }
            Msg::Loaded(path, None) => {
                self.settings.recent.retain(|known| *known != path);
                if self.shown.as_ref() == Some(&path) {
                    self.shown = self.settings.recent.first().cloned();
                }
            }
            Msg::Show(path) => self.shown = Some(path),
            Msg::Copy => {
                let picture = self.shown.clone().filter(|path| !is_gif(path));
                return picture.map(Effect::Copy).into_iter().collect();
            }
            Msg::Reveal => return self.shown.clone().map(Effect::Reveal).into_iter().collect(),
            Msg::ChooseFolder => {
                self.stage = Stage::Picking;
                return vec![Effect::PickFolder(self.folder())];
            }
            Msg::Picked(folder) => {
                self.stage = Stage::Panel;
                if let Some(folder) = folder {
                    return self.set(|settings| settings.folder = Some(folder));
                }
            }
            Msg::SystemFolder => return self.set(|settings| settings.folder = None),
            Msg::AskPermission => return vec![Effect::AskPermission],
            Msg::OpenPermission => return vec![Effect::OpenPermission],
            Msg::Dismiss => self.notice = None,
            Msg::Shortcuts(open) => self.shortcuts_open = open,
            Msg::Remap(keymap) => {
                self.keymap = keymap;
                let words = self.keymap.to_string();
                return self.set(|settings| settings.shortcuts = words);
            }
            Msg::Unheard(unheard) => self.unheard = unheard,
            Msg::Told(Ok(words)) => self.notice = Some(Notice::Done(words)),
            Msg::Told(Err(why)) => self.notice = Some(Notice::Problem(why)),
        }
        Vec::new()
    }
}

pub fn clock(at: Duration) -> String {
    let seconds = at.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
