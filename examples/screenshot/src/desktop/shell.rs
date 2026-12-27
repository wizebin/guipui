use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Local;
use guipui::geometry::{Point, Rect};
use guipui::paint::Color;
use guipui::paint::display::Hints;
use guipui_window::app::Handle;
use guipui_window::multi_window::Windows;
use guipui_window::{Request, Window};

use crate::app::{App, Effect, Msg, Placement};
use crate::desktop::system::System;
use crate::display::Display;
use crate::files::{load_thumb, record_gif, shoot};
use crate::recorder::Control;
use crate::view::{focus_confirm, overlay};

const SETTLE: Duration = Duration::from_millis(400);
const TICK: Duration = Duration::from_millis(100);
const SAME_PRESS: Duration = Duration::from_millis(300);
const NEW: Duration = Duration::from_millis(250);

pub type Post = Handle<Msg>;

pub struct Shell {
    pub app: App,
    pub post: Post,
    system: Box<dyn System>,
    settings_path: PathBuf,
    placed: Placement,
    window_on: Option<Display>,
    running: Arc<AtomicU64>,
    control: Control,
    opened: Instant,
    blurred: Option<Instant>,
    stale: bool,
    in_use: Option<usize>,
}

impl Shell {
    pub fn new(app: App, system: Box<dyn System>, post: Post, settings_path: PathBuf) -> Shell {
        let window_on = app.displays.iter().find(|display| display.primary).cloned();
        Shell {
            app,
            system,
            post,
            settings_path,
            placed: Placement::Hidden,
            window_on,
            running: Arc::default(),
            control: Control::default(),
            opened: Instant::now(),
            blurred: None,
            stale: false,
            in_use: None,
        }
    }

    pub fn start(&mut self) {
        for effect in self.app.start() {
            self.perform(effect);
        }
    }

    pub fn update(&mut self, message: Msg) {
        for effect in self.app.update(message) {
            self.perform(effect);
        }
        self.arrange();
        self.stale = true;
    }

    pub fn cover(&mut self, windows: &mut Windows<Msg>) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        let Placement::Cover { display: in_use } = self.app.placement() else {
            let names: Vec<String> = windows.names().map(str::to_owned).collect();
            names.iter().for_each(|name| windows.close(name));
            self.in_use = None;
            return;
        };
        for (index, display) in self.app.displays.iter().enumerate() {
            let (name, root) = (overlay_name(index), overlay(&self.app, index));
            if let Some(ui) = windows.ui(&name) {
                ui.set_root(root);
                focus_confirm(ui);
            } else {
                windows.open(&name, overlay_window(display), root).set_hints(Some(Hints::default()));
                windows.on_close(&name, Msg::Cancel);
            }
        }
        if self.in_use.replace(in_use) != Some(in_use) {
            windows.request(&overlay_name(in_use), Request::Focus);
        }
    }

    pub fn tray_pressed(&mut self, icon: Option<Rect>) {
        if self.blurred.take().is_none_or(|at| at.elapsed() > SAME_PRESS) {
            self.update(Msg::Tray(icon));
        }
    }

    pub fn blurred(&mut self) -> bool {
        let open = matches!(self.placed, Placement::Small { focus: true, .. });
        if !open || self.opened.elapsed() < NEW {
            return false;
        }
        self.blurred = Some(Instant::now());
        self.update(Msg::Blurred);
        true
    }

    fn arrange(&mut self) {
        let wanted = self.app.placement();
        if wanted == self.placed {
            return;
        }
        if !matches!(wanted, Placement::Hidden | Placement::Away) {
            self.system.step_forward();
            self.opened = Instant::now();
        }
        for request in requests(&self.placed, &wanted, self.window_on.as_ref()) {
            self.post.request(request);
        }
        if let Placement::Small { display, .. } = wanted {
            self.window_on = self.app.displays.get(display).cloned();
        }
        if wanted == Placement::Hidden {
            self.system.step_back();
        }
        self.placed = wanted;
    }

    fn perform(&mut self, effect: Effect) {
        let post = self.post.clone();
        let folder = self.app.folder();
        match effect {
            Effect::StartClock(run) => {
                self.running.store(run, Ordering::Relaxed);
                let running = self.running.clone();
                thread::spawn(move || tick(run, &running, &post));
            }
            Effect::StopClock => self.running.store(0, Ordering::Relaxed),
            Effect::Shoot(target) => {
                let (capture, displays) = (self.app.capture.clone(), self.app.displays.clone());
                thread::spawn(move || {
                    thread::sleep(SETTLE);
                    let now = Local::now().naive_local();
                    post.send(Msg::Shot(shoot(&*capture, &displays, target, &folder, now)));
                });
            }
            Effect::Record(plan) => {
                self.control = Control::default();
                let (capture, control) = (self.app.capture.clone(), self.control.clone());
                thread::spawn(move || {
                    thread::sleep(SETTLE);
                    let now = Local::now().naive_local();
                    let progress = |at: Duration| post.send(Msg::Progress(at));
                    let done = record_gif(&*capture, &plan, &folder, now, &control, &progress);
                    post.send(Msg::Recorded(done));
                });
            }
            Effect::StopRecording => self.control.stop(),
            Effect::DiscardRecording => self.control.discard(),
            Effect::Save => {
                if let Err(error) = self.app.settings.save(&self.settings_path) {
                    post.send(Msg::Told(Err(format!("The settings couldn't be saved: {error}"))));
                }
            }
            Effect::Load(paths) => {
                thread::spawn(move || {
                    for path in paths {
                        let thumb = load_thumb(&path);
                        post.send(Msg::Loaded(path, thumb));
                    }
                });
            }
            Effect::Copy(path) => self.tell(self.system.copy_picture(&path), "Copied."),
            Effect::Reveal(path) => {
                if let Err(why) = self.system.reveal(&path) {
                    post.send(Msg::Told(Err(why)));
                }
            }
            Effect::PickFolder(from) => self.pick(&from),
            Effect::AskPermission => self.system.ask_permission(),
            Effect::OpenPermission => {
                if let Err(why) = self.system.open_permission() {
                    post.send(Msg::Told(Err(why)));
                }
            }
            Effect::Quit => post.request(Request::Close),
        }
    }

    fn tell(&self, result: Result<(), String>, done: &str) {
        self.post.send(Msg::Told(result.map(|()| done.to_owned())));
    }

    fn pick(&self, from: &Path) {
        let post = self.post.clone();
        self.system.pick_folder(from, Box::new(move |folder| post.send(Msg::Picked(folder))));
    }
}

fn tick(run: u64, running: &AtomicU64, post: &Post) {
    let start = Instant::now();
    while running.load(Ordering::Relaxed) == run {
        thread::sleep(TICK);
        post.send(Msg::Tick { run, elapsed: start.elapsed() });
    }
}

fn overlay_name(index: usize) -> String {
    format!("overlay-{index}")
}

fn overlay_window(display: &Display) -> Window {
    Window {
        title: "Screenshot".to_owned(),
        display: Some(display.id),
        cover: true,
        background: Color::TRANSPARENT,
        transparent: true,
        decorated: false,
        resizable: false,
        on_top: true,
        in_dock: false,
        ..Window::default()
    }
}

/// The window takes logical pixels of the scale it has now, and Windows places it in physical ones.
fn logical(corner: Point, window_on: Option<&Display>) -> Point {
    let ratio = window_on.map_or(1.0, |display| display.density() / display.scale);
    Point::new(corner.x * ratio, corner.y * ratio)
}

fn requests(from: &Placement, to: &Placement, window_on: Option<&Display>) -> Vec<Request> {
    let mut requests = Vec::new();
    if matches!(from, Placement::Small { .. }) {
        requests.push(Request::Visible(false));
    }
    if let Placement::Small { corner, size, focus, .. } = to {
        requests.extend([Request::Move(logical(*corner, window_on)), Request::Resize(*size)]);
        requests.push(Request::Visible(true));
        if *focus {
            requests.push(Request::Focus);
        }
    }
    requests
}

#[cfg(test)]
mod tests {
    use guipui::geometry::{Point, Size};
    use guipui_window::Request;

    use super::requests;
    use crate::app::Placement;
    use crate::capture::Capture;
    use crate::capture::fake::Fake;

    #[test]
    fn the_window_is_never_seen_moving_and_leaves_the_displays_to_their_overlays() {
        let displays = Fake::pair().displays();
        let small =
            Placement::Small { display: 0, corner: Point::new(9.0, 30.0), size: Size::new(300.0, 48.0), focus: true };
        let cover = Placement::Cover { display: 1 };
        let on = displays.first();
        assert_eq!(
            requests(&small, &small, on),
            [
                Request::Visible(false),
                Request::Move(Point::new(9.0, 30.0)),
                Request::Resize(Size::new(300.0, 48.0)),
                Request::Visible(true),
                Request::Focus,
            ]
        );
        assert_eq!(requests(&small, &cover, on), [Request::Visible(false)]);
        assert_eq!(requests(&cover, &Placement::Hidden, on), []);
        assert_eq!(requests(&Placement::Hidden, &Placement::Away, on), []);
    }
}
