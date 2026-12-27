use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use guipui::event::Direction;
use guipui::geometry::{Point, Rect, Size};
use guipui_window::app::Handle;
use web_time::Instant;

use crate::arrange::{Arranged, Choices, Column, Total};
use crate::colors::{DARK, LIGHT, Look, Painted, of_tiles};
use crate::highlight::{Highlight, Query};
use crate::platform::choose_folder;
use crate::privacy::Privacy;
use crate::reveal::reveal;
use crate::scan::Progress;
use crate::tree::{Measure, NodeIndex, ROOT, Skipped, Tree};
use crate::treemap::Treemap;
use crate::words;
use crate::work::{Asked, News, Office, Reading, Task};

const DOUBLE_PRESS: Duration = Duration::from_millis(400);
const SIDEBAR: f32 = 460.0;
const NARROWEST_SIDEBAR: f32 = 340.0;
const WIDEST_SIDEBAR: f32 = 760.0;

pub const SMALLEST: [(u64, &str); 7] = [
    (0, "Files of any size"),
    (10_000, "Over 10 KB"),
    (100_000, "Over 100 KB"),
    (1_000_000, "Over 1 MB"),
    (10_000_000, "Over 10 MB"),
    (100_000_000, "Over 100 MB"),
    (1_000_000_000, "Over 1 GB"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    News,
    Tick(Asked),
    ChooseFolder,
    Open(PathBuf),
    OpenHome,
    OpenDisk,
    Reload,
    Rescan(NodeIndex),
    RescanSelected,
    Stop,
    Pick(NodeIndex),
    Press(NodeIndex),
    Expand(NodeIndex, bool),
    PointAt(Option<Point>),
    PressMap(Point),
    MenuOnMap(Point),
    Menu { node: NodeIndex, at: Point },
    CloseMenu,
    Step(Direction),
    Zoom(NodeIndex),
    ZoomToSelected,
    ZoomOut,
    Back,
    Search(String),
    FocusSearch,
    NextMatch,
    LightKind(Box<str>),
    ClearHighlight,
    Measured(Measure),
    IgnoreBelow(u64),
    SortBy(Column),
    SwitchTheme,
    Reveal(NodeIndex),
    RevealSelected,
    ShowSkipped(bool),
    IncludePrivate,
    DragSidebar(f32),
    WidenSidebar(f32),
    ForgetProblem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub node: NodeIndex,
    pub depth: u16,
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KindRow {
    pub kind: Box<str>,
    pub slot: Option<u8>,
    pub total: Total,
}

pub struct Loaded {
    pub tree: Arc<Tree>,
    pub arranged: Arc<Arranged>,
    pub highlight: Option<Arc<Highlight>>,
    pub rows: Arc<Vec<Row>>,
    pub kinds: Arc<Vec<KindRow>>,
    pub map: Arc<Treemap>,
    pub colors: Arc<Vec<[f32; 3]>>,
    pub selected: NodeIndex,
    pub selected_rect: Option<Rect>,
    pub pointed_at: Option<(NodeIndex, Rect)>,
    pub zoom: NodeIndex,
    pub took: Duration,
    opened: HashSet<NodeIndex>,
}

pub struct Underway {
    asked: Asked,
    pub progress: Arc<Progress>,
    pub started: Instant,
    pub name: String,
    pub expected: Option<u64>,
}

impl Underway {
    pub fn fraction(&self) -> Option<f32> {
        let files = self.progress.files.load(Ordering::Relaxed);
        self.expected.map(|expected| (files as f32 / expected.max(1) as f32).min(1.0))
    }
}

pub struct App {
    pub office: Office,
    privacy: Privacy,
    pub look: Look,
    pub loaded: Option<Loaded>,
    pub underway: Option<Underway>,
    pub choices: Choices,
    pub query: Query,
    pub menu: Option<(NodeIndex, Point)>,
    pub showing_skipped: bool,
    pub problem: Option<String>,
    pub sidebar: f32,
    map_rect: Rect,
    painted: Painted,
    asked: Asked,
    arranging: Option<Asked>,
    lighting: Option<Asked>,
    pressed: Option<(NodeIndex, Instant)>,
    next_match: usize,
    pub scroll_to_row: bool,
    pub focus: Option<&'static str>,
}

fn rows(tree: &Tree, arranged: &Arranged, opened: &HashSet<NodeIndex>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut waiting = vec![(ROOT, 0)];
    while let Some((node, depth)) = waiting.pop() {
        let open = opened.contains(&node);
        rows.push(Row { node, depth, open });
        if open {
            waiting.extend(arranged.in_order(tree, node).iter().rev().map(|child| (*child, depth + 1)));
        }
    }
    rows
}

impl Loaded {
    fn new(reading: Reading, before: Option<Loaded>) -> Loaded {
        let Reading { tree, arranged, highlight, took, .. } = reading;
        let before = before.filter(|before| before.tree.root == tree.root);
        let mut opened = HashSet::from([ROOT]);
        let (mut selected, mut zoom) = (ROOT, ROOT);
        if let Some(before) = &before {
            let still = |node: &NodeIndex| before.tree.counterpart(*node, &tree);
            opened = before.opened.iter().filter_map(still).collect();
            selected = before.tree.nearest_counterpart(before.selected, &tree);
            zoom = before.tree.nearest_counterpart(before.zoom, &tree);
        }
        if !tree.node(zoom).is_folder() {
            zoom = tree.parent(zoom).unwrap_or(ROOT);
        }
        Loaded {
            tree,
            arranged,
            highlight,
            rows: Arc::default(),
            kinds: Arc::default(),
            map: Arc::default(),
            colors: Arc::default(),
            selected,
            selected_rect: None,
            pointed_at: None,
            zoom,
            took,
            opened,
        }
    }

    fn list_rows(&mut self) {
        self.rows = Arc::new(rows(&self.tree, &self.arranged, &self.opened));
    }

    fn lay_out(&mut self, size: Size) {
        self.map = Arc::new(Treemap::new(&self.tree, &self.arranged, self.zoom, size));
        self.selected_rect = self.map.rect_of(&self.tree, self.selected);
        self.pointed_at = None;
    }

    fn color(&mut self, look: &Look, painted: &Painted) {
        let highlight = self.highlight.as_deref();
        self.colors = Arc::new(of_tiles(look, &self.tree, &self.arranged, painted, highlight, &self.map));
    }

    fn list_kinds(&mut self, painted: &Painted) {
        let kinds = self.tree.kinds.iter().zip(&self.arranged.kinds).filter(|(_, total)| total.files > 0);
        let row =
            |(kind, total): (_, &Total)| KindRow { kind: Box::clone(kind), slot: painted.slot(kind), total: *total };
        let mut kinds: Vec<KindRow> = kinds.map(row).collect();
        kinds.sort_by(|one, other| {
            let first = |row: &KindRow| (std::cmp::Reverse(row.total.bytes), std::cmp::Reverse(row.total.files));
            first(one).cmp(&first(other)).then_with(|| one.kind.cmp(&other.kind))
        });
        self.kinds = Arc::new(kinds);
    }

    fn select(&mut self, node: NodeIndex) {
        self.selected = node;
        self.selected_rect = self.map.rect_of(&self.tree, node);
    }

    fn open_down_to(&mut self, node: NodeIndex) {
        let before = self.opened.len();
        self.opened.extend(self.tree.upward(node).skip(1));
        if self.opened.len() != before {
            self.list_rows();
        }
    }

    pub fn selected_folder(&self) -> NodeIndex {
        match self.tree.node(self.selected).is_folder() {
            true => self.selected,
            false => self.tree.parent(self.selected).unwrap_or(ROOT),
        }
    }

    pub fn failures(&self) -> usize {
        self.tree.skipped.iter().filter(|(_, why)| why.is_a_failure()).count()
    }

    pub fn left_out(&self, reason: Skipped) -> usize {
        self.tree.skipped.iter().filter(|(_, why)| *why == reason).count()
    }

    pub fn selected_row(&self) -> Option<usize> {
        self.rows.iter().position(|row| row.node == self.selected)
    }
}

impl App {
    pub fn new(handle: Handle<Msg>, privacy: Privacy) -> App {
        App {
            office: Office::new(handle),
            privacy,
            look: DARK,
            loaded: None,
            underway: None,
            choices: Choices::default(),
            query: Query::default(),
            menu: None,
            showing_skipped: false,
            problem: None,
            sidebar: SIDEBAR,
            map_rect: Rect::default(),
            painted: Painted::default(),
            asked: 0,
            arranging: None,
            lighting: None,
            pressed: None,
            next_match: 0,
            scroll_to_row: false,
            focus: None,
        }
    }

    fn ask(&mut self) -> Asked {
        self.asked += 1;
        self.asked
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.underway.is_some() || self.arranging.is_some() || self.lighting.is_some()
    }

    fn catch_up(&mut self) {
        while let Ok(news) = self.office.news.try_recv() {
            self.hear(news);
        }
    }

    #[cfg(test)]
    pub fn wait_for_news(&mut self) {
        if let Ok(news) = self.office.news.recv_timeout(Duration::from_secs(20)) {
            self.hear(news);
        }
    }

    fn hear(&mut self, news: News) {
        match news {
            News::Read(asked, reading) => {
                if self.underway.as_ref().is_some_and(|underway| underway.asked == asked) {
                    self.underway = None;
                    match reading {
                        Ok(reading) => self.show(reading),
                        Err(why) => self.problem = Some(words::stopped(why).to_owned()),
                    }
                }
            }
            News::Arranged(asked, arranged, highlight) if self.arranging == Some(asked) => {
                self.arranging = None;
                if let Some(loaded) = &mut self.loaded {
                    loaded.arranged = arranged;
                    loaded.highlight = highlight;
                    loaded.list_rows();
                    loaded.list_kinds(&self.painted);
                }
                self.draw_map();
            }
            News::Lit(asked, highlight) if self.lighting == Some(asked) => {
                self.lighting = None;
                if let Some(loaded) = &mut self.loaded {
                    loaded.highlight = highlight;
                }
                self.color_map();
            }
            News::Arranged(..) | News::Lit(..) => {}
        }
    }

    fn show(&mut self, reading: Reading) {
        (self.arranging, self.lighting) = (None, None);
        let stale_choices = reading.arranged.choices != self.choices;
        let stale_query = reading.query != self.query;
        let before = self.loaded.take();
        if before.as_ref().is_none_or(|before| before.tree.root != reading.tree.root) {
            self.painted = Painted::default();
        }
        self.painted.follow(&reading.tree, &reading.arranged);
        self.problem = None;
        self.menu = None;
        self.pressed = None;
        self.next_match = 0;
        let mut loaded = Loaded::new(reading, before);
        loaded.list_rows();
        loaded.list_kinds(&self.painted);
        self.loaded = Some(loaded);
        self.draw_map();
        if stale_choices {
            self.arrange();
        } else if stale_query {
            self.light();
        }
    }

    fn draw_map(&mut self) {
        if let Some(loaded) = &mut self.loaded {
            loaded.lay_out(self.map_rect.size());
        }
        self.color_map();
    }

    fn color_map(&mut self) {
        if let Some(loaded) = &mut self.loaded {
            loaded.color(&self.look, &self.painted);
        }
    }

    pub fn place_map(&mut self, rect: Rect) -> bool {
        let resized = rect.size() != self.map_rect.size();
        self.map_rect = rect;
        if resized {
            self.draw_map();
        }
        resized
    }

    pub fn open(&mut self, folder: PathBuf) {
        // Explorer can't select a path in the form `canonicalize` gives on Windows.
        let folder = if cfg!(windows) { std::path::absolute(&folder) } else { folder.canonicalize() }.unwrap_or(folder);
        let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
        let same = self.loaded.as_ref().filter(|loaded| loaded.tree.root == folder);
        let expected = same.map(|loaded| loaded.tree.file_count() as u64);
        self.read(Task::Whole(folder), name, expected);
    }

    fn read(&mut self, task: Task, name: String, expected: Option<u64>) {
        self.stop();
        let asked = self.ask();
        let progress = Arc::new(Progress::default());
        self.problem = None;
        self.underway = Some(Underway { asked, progress: progress.clone(), started: Instant::now(), name, expected });
        self.office.read(asked, task, self.privacy.clone(), self.choices, self.query.clone(), progress);
    }

    fn stop(&mut self) {
        if let Some(underway) = self.underway.take() {
            underway.progress.cancel();
        }
    }

    fn rescan(&mut self, node: NodeIndex) {
        let Some(loaded) = &self.loaded else { return };
        let folder = if loaded.tree.node(node).is_folder() { Some(node) } else { loaded.tree.parent(node) };
        match folder {
            Some(ROOT) | None => self.open(loaded.tree.root.clone()),
            Some(folder) => {
                let name = loaded.tree.name(folder);
                self.read(Task::Part(loaded.tree.clone(), folder), name, None);
            }
        }
    }

    fn arrange(&mut self) {
        let Some(tree) = self.loaded.as_ref().map(|loaded| loaded.tree.clone()) else { return };
        let asked = self.ask();
        self.arranging = Some(asked);
        self.lighting = None;
        self.office.arrange(asked, tree, self.choices, self.query.clone());
    }

    fn light(&mut self) {
        self.next_match = 0;
        if self.arranging.is_some() {
            self.arrange();
            return;
        }
        let Some(loaded) = &self.loaded else { return };
        let (tree, arranged) = (loaded.tree.clone(), loaded.arranged.clone());
        let asked = self.ask();
        self.lighting = Some(asked);
        self.office.light(asked, tree, arranged, self.query.clone());
    }

    fn zoom(&mut self, node: NodeIndex) {
        let Some(loaded) = &mut self.loaded else { return };
        if loaded.tree.node(node).is_folder() && loaded.zoom != node {
            loaded.zoom = node;
            self.draw_map();
        }
    }

    fn show_node(&mut self, node: NodeIndex) {
        let Some(loaded) = &mut self.loaded else { return };
        loaded.open_down_to(node);
        loaded.select(node);
        let needs_zoom = !loaded.tree.is_within(node, loaded.zoom);
        self.scroll_to_row = true;
        if needs_zoom {
            self.zoom(ROOT);
        }
    }

    fn pressed_twice(&mut self, node: NodeIndex, now: Instant) -> bool {
        let before = self.pressed.replace((node, now));
        let twice = before.is_some_and(|(other, when)| other == node && now.duration_since(when) < DOUBLE_PRESS);
        if twice {
            self.pressed = None;
        }
        twice
    }

    fn press_map(&mut self, point: Point) {
        let Some(loaded) = &self.loaded else { return };
        let Some((node, _)) = loaded.map.at(point) else { return };
        let line = loaded.tree.line_to(node);
        let inward = line.iter().skip_while(|at| **at != loaded.zoom).nth(1).copied();
        self.show_node(node);
        if self.pressed_twice(node, Instant::now())
            && let Some(inward) = inward
        {
            self.zoom(inward);
        }
    }

    fn step(&mut self, direction: Direction) {
        let Some(loaded) = &self.loaded else { return };
        let middle = Rect::new(self.map_rect.width * 0.5, self.map_rect.height * 0.5, 0.0, 0.0);
        let next = match loaded.selected == loaded.zoom {
            true => loaded.map.at(middle.center()).map(|(node, _)| node),
            false => loaded.map.beside(loaded.selected_rect.unwrap_or(middle), direction),
        };
        if let Some(next) = next {
            self.show_node(next);
        }
    }

    fn next_match(&mut self) {
        let Some(highlight) = self.loaded.as_ref().and_then(|loaded| loaded.highlight.clone()) else { return };
        if let Some(node) = highlight.biggest.get(self.next_match % highlight.biggest.len().max(1)) {
            self.next_match += 1;
            self.show_node(*node);
        }
    }

    pub fn slot(&self, kind: &str) -> Option<u8> {
        self.painted.slot(kind)
    }

    pub fn match_shown(&self) -> Option<usize> {
        let listed = self.loaded.as_ref()?.highlight.as_ref()?.biggest.len();
        (self.next_match > 0 && listed > 0).then(|| (self.next_match - 1) % listed + 1)
    }

    fn reveal(&mut self, node: NodeIndex) {
        let Some(loaded) = &self.loaded else { return };
        if reveal(&loaded.tree.path(node)).is_err() {
            self.problem = Some("The file manager couldn't be opened.".to_owned());
        }
    }

    fn back(&mut self) {
        if self.problem.take().is_some() {
            return;
        }
        if self.query.is_empty() {
            self.update(Msg::ZoomOut);
        } else {
            self.update(Msg::ClearHighlight);
        }
    }

    pub fn update(&mut self, message: Msg) {
        match message {
            Msg::News => self.catch_up(),
            Msg::Tick(asked) => {
                if self.underway.as_ref().is_some_and(|underway| underway.asked == asked) {
                    self.office.tick(asked);
                }
            }
            Msg::ChooseFolder => {
                let near = self.loaded.as_ref().map(|loaded| loaded.tree.root.clone());
                choose_folder(&self.office.handle, near);
            }
            Msg::Open(folder) => self.open(folder),
            Msg::OpenHome => {
                if let Some(home) = std::env::home_dir() {
                    self.open(home);
                }
            }
            Msg::OpenDisk => self.open(PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" })),
            Msg::Reload => self.rescan(ROOT),
            Msg::Rescan(node) => {
                self.menu = None;
                self.rescan(node);
            }
            Msg::RescanSelected => {
                if let Some(selected) = self.loaded.as_ref().map(|loaded| loaded.selected) {
                    self.rescan(selected);
                }
            }
            Msg::Stop => self.stop(),
            Msg::Pick(node) => {
                if let Some(loaded) = &mut self.loaded {
                    loaded.select(node);
                }
            }
            Msg::Press(node) => {
                self.update(Msg::Pick(node));
                if self.pressed_twice(node, Instant::now()) {
                    self.zoom(node);
                }
            }
            Msg::Expand(node, open) => {
                if let Some(loaded) = &mut self.loaded {
                    let changed = if open { loaded.opened.insert(node) } else { loaded.opened.remove(&node) };
                    if changed {
                        loaded.list_rows();
                    }
                }
            }
            Msg::PointAt(point) => {
                if let Some(loaded) = &mut self.loaded {
                    loaded.pointed_at = point.and_then(|point| loaded.map.at(point));
                }
            }
            Msg::PressMap(point) => self.press_map(point),
            Msg::MenuOnMap(at) => {
                let local = Point::new(at.x - self.map_rect.x, at.y - self.map_rect.y);
                let under = self.loaded.as_ref().and_then(|loaded| loaded.map.at(local));
                if let Some((node, _)) = under {
                    self.update(Msg::Menu { node, at });
                }
            }
            Msg::Menu { node, at } => {
                self.show_node(node);
                self.menu = Some((node, at));
            }
            Msg::CloseMenu => self.menu = None,
            Msg::Step(direction) => self.step(direction),
            Msg::Zoom(node) => {
                self.menu = None;
                self.zoom(node);
            }
            Msg::ZoomToSelected => {
                if let Some(folder) = self.loaded.as_ref().map(Loaded::selected_folder) {
                    self.zoom(folder);
                }
            }
            Msg::ZoomOut => {
                let out = self.loaded.as_ref().and_then(|loaded| loaded.tree.parent(loaded.zoom));
                if let Some(out) = out {
                    self.zoom(out);
                }
            }
            Msg::Back => self.back(),
            Msg::Search(words) => {
                self.query.words = words;
                self.light();
            }
            Msg::FocusSearch => self.focus = Some("search"),
            Msg::NextMatch => self.next_match(),
            Msg::LightKind(kind) => {
                if !self.query.kinds.remove(&kind) {
                    self.query.kinds.insert(kind);
                }
                self.light();
            }
            Msg::ClearHighlight => {
                self.query = Query::default();
                self.light();
            }
            Msg::Measured(measure) => {
                self.choices.measure = measure;
                self.arrange();
            }
            Msg::IgnoreBelow(smallest) => {
                self.choices.smallest = smallest;
                self.arrange();
            }
            Msg::SortBy(column) => {
                self.choices.sorting = self.choices.sorting.pressed(column);
                self.arrange();
            }
            Msg::SwitchTheme => {
                self.look = if self.look.is_dark { LIGHT } else { DARK };
                self.color_map();
            }
            Msg::Reveal(node) => {
                self.menu = None;
                self.reveal(node);
            }
            Msg::RevealSelected => {
                if let Some(selected) = self.loaded.as_ref().map(|loaded| loaded.selected) {
                    self.reveal(selected);
                }
            }
            Msg::ShowSkipped(shown) => self.showing_skipped = shown,
            Msg::IncludePrivate => {
                self.privacy = Privacy::open();
                self.showing_skipped = false;
                self.rescan(ROOT);
            }
            Msg::DragSidebar(to) => self.sidebar = to.clamp(NARROWEST_SIDEBAR, WIDEST_SIDEBAR),
            Msg::WidenSidebar(by) => self.update(Msg::DragSidebar(self.sidebar + by)),
            Msg::ForgetProblem => self.problem = None,
        }
    }
}
