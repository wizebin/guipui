use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread;

use guipui::paint::canvas::Canvas;
use guipui::paint::image::Pixmap;
use kurbo::{Point, Rect};
use resvg::tiny_skia::{self, Transform};
use resvg::usvg::{ImageHrefResolver, Options, Tree, fontdb::Database};

use crate::document::{Document, NAMESPACE, mentioned_ids};
use crate::platform::load_fonts;
use crate::shape::Kind;
use crate::values::number;
use crate::xml::{Element, Key, Node};

const LARGEST: f64 = 4096.0;
const MARK: &str = "guipui-measured-";

#[derive(Clone)]
pub struct Typefaces {
    found: Arc<OnceLock<Arc<Database>>>,
    system: bool,
}

impl Typefaces {
    pub fn system() -> Typefaces {
        Typefaces { found: Arc::default(), system: true }
    }

    #[cfg(test)]
    pub fn none() -> Typefaces {
        Typefaces { found: Arc::default(), system: false }
    }

    fn database(&self) -> Arc<Database> {
        let find = || {
            let mut database = Database::new();
            if self.system {
                load_fonts(&mut database);
            }
            Arc::new(database)
        };
        self.found.get_or_init(find).clone()
    }
}

/// Pictures inside the file are drawn. Anything it points to outside itself never is.
fn tree(text: &str, typefaces: &Typefaces) -> Result<Tree, String> {
    let options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: if text.contains("<text") || text.contains(":text") { typefaces.database() } else { Arc::default() },
        ..Options::default()
    };
    match catch_unwind(AssertUnwindSafe(|| Tree::from_str(text, &options))) {
        Ok(parsed) => parsed.map_err(|problem| problem.to_string()),
        Err(_) => Err("the renderer gave up on it".to_owned()),
    }
}

fn sized_root(document: &Document) -> Element {
    let page = document.page();
    let mut root = document.root().shell();
    let (width, height) = (number(page.width()), number(page.height()));
    root.set("viewBox", &format!("0 0 {width} {height}"));
    root.set("width", &width);
    root.set("height", &height);
    ["x", "y", "preserveAspectRatio"].iter().for_each(|name| root.unset(name));
    if !root.name.contains(':') && root.get("xmlns").is_none() {
        root.set("xmlns", NAMESPACE);
    }
    if root.get("xmlns:xlink").is_none() {
        root.set("xmlns:xlink", "http://www.w3.org/1999/xlink");
    }
    root
}

#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Whole,
    Below,
    Moving,
    Above,
}

struct Writer<'a> {
    out: String,
    layer: Layer,
    moving: &'a HashSet<Key>,
    reached: bool,
    drew: bool,
}

impl Writer<'_> {
    fn holds_moving(&self, element: &Element) -> bool {
        element.elements().any(|child| self.moving.contains(&child.key) || self.holds_moving(child))
    }

    fn child(&mut self, element: &Element) {
        if self.layer == Layer::Whole || Kind::of(element).is_none() {
            element.write(&mut self.out);
            return;
        }
        let moves = self.moving.contains(&element.key);
        if !moves && self.holds_moving(element) {
            element.write_open(&mut self.out, false);
            self.children(element);
            element.write_close(&mut self.out);
            return;
        }
        self.reached |= moves;
        let own = match (moves, self.reached) {
            (true, _) => Layer::Moving,
            (false, false) => Layer::Below,
            (false, true) => Layer::Above,
        };
        if own == self.layer {
            self.drew = true;
            element.write(&mut self.out);
        } else {
            self.out.push_str("<defs>");
            element.write(&mut self.out);
            self.out.push_str("</defs>");
        }
    }

    fn children(&mut self, element: &Element) {
        for child in &element.children {
            match child {
                Node::Element(child) => self.child(child),
                Node::Raw(raw) => self.out.push_str(raw),
            }
        }
    }
}

fn layer_text(document: &Document, layer: Layer, moving: &HashSet<Key>) -> Option<String> {
    let mut writer = Writer { out: String::from(&*document.tree.prolog), layer, moving, reached: false, drew: false };
    let root = sized_root(document);
    root.write_open(&mut writer.out, false);
    writer.children(document.root());
    root.write_close(&mut writer.out);
    (writer.drew || layer == Layer::Whole).then_some(writer.out)
}

pub fn measure(document: &Document, typefaces: &Typefaces) -> HashMap<Key, Rect> {
    let mut wanted: Vec<(Key, String)> = Vec::new();
    document.root().for_each(&mut |element| {
        if Kind::of(element).is_some_and(Kind::needs_measuring) && element.key != document.root().key {
            let mark = element.id().map_or_else(|| format!("{MARK}{}", element.key.0), str::to_owned);
            wanted.push((element.key, mark));
        }
    });
    if wanted.is_empty() {
        return HashMap::new();
    }
    let used: HashSet<String> = mentioned_ids(document.root()).into_iter().collect();
    let marks: HashMap<Key, &str> = wanted.iter().map(|(key, mark)| (*key, mark.as_str())).collect();
    let mut plain = document.clone();
    let mut root = sized_root(document);
    root.children = document.root().children.clone();
    root.change_each(&mut |element| {
        if let Some(mark) = marks.get(&element.key) {
            element.set("id", mark);
        }
        if Kind::of(element).is_some() && !element.id().is_some_and(|id| used.contains(id)) {
            element.unset("transform");
        }
    });
    plain.tree.root = Arc::new(root);
    let Ok(tree) = tree(&plain.write(), typefaces) else { return HashMap::new() };
    let sized = wanted.iter().filter_map(|(key, mark)| {
        let bounds = tree.node_by_id(mark)?.abs_bounding_box();
        let [left, top, right, bottom] = [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()].map(f64::from);
        Some((*key, Rect::new(left, top, right, bottom)))
    });
    sized.filter(|(_, bounds)| bounds.width() > 0.0 || bounds.height() > 0.0).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub corner: Point,
    pub scale: f64,
    pub width: u32,
    pub height: u32,
}

impl Window {
    pub fn region(&self) -> Rect {
        let size = (f64::from(self.width) / self.scale, f64::from(self.height) / self.scale);
        Rect::from_origin_size(self.corner, size)
    }

    fn covering(&self, region: Rect) -> Option<Window> {
        let coarser = (region.width().max(region.height()) * self.scale / LARGEST).max(1.0);
        let scale = self.scale / coarser;
        let left = ((region.x0 - self.corner.x) * scale).floor();
        let top = ((region.y0 - self.corner.y) * scale).floor();
        let right = ((region.x1 - self.corner.x) * scale).ceil();
        let bottom = ((region.y1 - self.corner.y) * scale).ceil();
        let (width, height) = ((right - left).max(0.0) as u32, (bottom - top).max(0.0) as u32);
        let corner = Point::new(self.corner.x + left / scale, self.corner.y + top / scale);
        (width > 0 && height > 0).then_some(Window { corner, scale, width, height })
    }
}

#[derive(Clone, Debug)]
pub struct Split {
    pub session: u64,
    pub moving: Arc<HashSet<Key>>,
    pub slides: bool,
    pub reach: Rect,
}

#[derive(Clone)]
pub struct Job {
    pub revision: u64,
    pub document: Document,
    pub window: Window,
    pub split: Option<Split>,
}

#[derive(Clone)]
pub struct Picture {
    pub canvas: Canvas,
    pub region: Rect,
}

#[derive(Clone)]
pub struct Frame {
    pub revision: u64,
    pub session: Option<u64>,
    pub below: Picture,
    pub moving: Option<Picture>,
    pub above: Option<Picture>,
    pub problem: Option<String>,
}

fn paint(tree: Option<&Tree>, window: Window) -> Picture {
    let empty = || Picture { canvas: Canvas::new(1, 1), region: Rect::ZERO };
    let Some(mut pixels) = tiny_skia::Pixmap::new(window.width.max(1), window.height.max(1)) else { return empty() };
    let scale = window.scale;
    let shift = window.corner.to_vec2() * -scale;
    let place = Transform::from_row(scale as f32, 0.0, 0.0, scale as f32, shift.x as f32, shift.y as f32);
    if let Some(tree) = tree {
        // A picture cut short is better than none.
        catch_unwind(AssertUnwindSafe(|| resvg::render(tree, place, &mut pixels.as_mut()))).ok();
    }
    let (width, height) = (pixels.width(), pixels.height());
    let mut data = pixels.take();
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    let canvas = Canvas::new(0, 0);
    canvas.draw(|painter| *painter.pixels() = Pixmap::picture(width, height, data));
    Picture { canvas, region: window.region() }
}

struct Kept {
    session: u64,
    window: Window,
    below: Picture,
    above: Option<Picture>,
    moving: Option<Picture>,
}

pub struct Renderer {
    typefaces: Typefaces,
    whole: Option<(u64, Result<Tree, String>)>,
    kept: Option<Kept>,
}

impl Renderer {
    pub fn new(typefaces: Typefaces) -> Renderer {
        Renderer { typefaces, whole: None, kept: None }
    }

    fn layer(&self, job: &Job, layer: Layer, moving: &HashSet<Key>) -> Option<Tree> {
        tree(&layer_text(&job.document, layer, moving)?, &self.typefaces).ok()
    }

    pub fn draw(&mut self, job: &Job) -> Frame {
        match &job.split {
            Some(split) => self.draw_split(job, split),
            None => self.draw_whole(job),
        }
    }

    fn draw_whole(&mut self, job: &Job) -> Frame {
        self.kept = None;
        if self.whole.as_ref().is_none_or(|(revision, _)| *revision != job.revision) {
            let text = layer_text(&job.document, Layer::Whole, &HashSet::new()).unwrap_or_default();
            self.whole = Some((job.revision, tree(&text, &self.typefaces)));
        }
        let parsed = self.whole.as_ref().map(|(_, parsed)| parsed.as_ref());
        Frame {
            revision: job.revision,
            session: None,
            below: paint(parsed.and_then(Result::ok), job.window),
            moving: None,
            above: None,
            problem: parsed.and_then(Result::err).cloned(),
        }
    }

    fn draw_split(&mut self, job: &Job, split: &Split) -> Frame {
        let fresh = |kept: &Kept| kept.session == split.session && kept.window == job.window;
        let kept = self.kept.take().filter(fresh).unwrap_or_else(|| {
            let below = self.layer(job, Layer::Below, &split.moving);
            let above = self.layer(job, Layer::Above, &split.moving);
            Kept {
                session: split.session,
                window: job.window,
                below: paint(below.as_ref(), job.window),
                above: above.map(|tree| paint(Some(&tree), job.window)),
                moving: None,
            }
        });
        let still = kept.moving.clone().filter(|_| split.slides);
        let moving = still.or_else(|| {
            let shown = job.window.region();
            // What slides may start out of sight and be brought in.
            let margin = if split.slides { 1.0 } else { 0.0 };
            let near = shown.inflate(shown.width() * margin, shown.height() * margin);
            let window = job.window.covering(split.reach.intersect(near))?;
            Some(paint(Some(&self.layer(job, Layer::Moving, &split.moving)?), window))
        });
        let frame = Frame {
            revision: job.revision,
            session: Some(split.session),
            below: kept.below.clone(),
            moving: moving.clone(),
            above: kept.above.clone(),
            problem: None,
        };
        self.kept = Some(Kept { moving, ..kept });
        frame
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
struct Desk {
    job: Mutex<Option<Job>>,
    arrived: Condvar,
    done: Mutex<Option<Frame>>,
}

pub enum Studio {
    Thread(Arc<StudioThread>),
    /// Draws as it's asked, for a test and for a browser, which has no threads.
    Here(Box<Renderer>, Option<Frame>),
}

pub struct StudioThread(Desk);

impl Studio {
    pub fn threaded(typefaces: Typefaces, done: impl Fn() + Send + 'static) -> Studio {
        let shared = Arc::new(StudioThread(Desk::default()));
        let desk = shared.clone();
        thread::spawn(move || {
            let mut renderer = Renderer::new(typefaces);
            loop {
                let job = {
                    let mut waiting = locked(&desk.0.job);
                    loop {
                        match waiting.take() {
                            Some(job) => break job,
                            None => {
                                waiting = desk.0.arrived.wait(waiting).unwrap_or_else(|poisoned| poisoned.into_inner());
                            }
                        }
                    }
                };
                let frame = renderer.draw(&job);
                *locked(&desk.0.done) = Some(frame);
                done();
            }
        });
        Studio::Thread(shared)
    }

    pub fn here(typefaces: Typefaces) -> Studio {
        Studio::Here(Box::new(Renderer::new(typefaces)), None)
    }

    pub fn ask(&mut self, job: Job) {
        match self {
            Studio::Thread(shared) => {
                *locked(&shared.0.job) = Some(job);
                shared.0.arrived.notify_one();
            }
            Studio::Here(renderer, done) => *done = Some(renderer.draw(&job)),
        }
    }

    pub fn collect(&mut self) -> Option<Frame> {
        match self {
            Studio::Thread(shared) => locked(&shared.0.done).take(),
            Studio::Here(_, done) => done.take(),
        }
    }
}
