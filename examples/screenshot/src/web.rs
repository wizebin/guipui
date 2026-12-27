//! The application as one page: its windows float over a made-up desktop, and what's taken is held until it's downloaded.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{Local, NaiveDateTime};
use guipui::element::Element;
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::canvas::Canvas;
use guipui::paint::display::Hints;
use guipui::ui::Ui;
#[cfg(target_arch = "wasm32")]
use guipui_window::app::run_app;
use guipui_window::app::{App as Shown, Handle};
use guipui_window::dialog::Dialog;
#[cfg(target_arch = "wasm32")]
use guipui_window::{RunError, Window};
use web_time::Instant;

use crate::app::{App, Effect, Msg, Stage};
use crate::capture::fake::Fake;
use crate::capture::{Capture, Target, take};
use crate::display::Display;
use crate::files::{Saved, Thumb, encode_png, first_frame, free_path};
use crate::gif_file::GifFile;
use crate::picture::stretch;
use crate::recorder::Plan;
use crate::settings::Settings;
use crate::view::focus_confirm;
use crate::view::page::{PAGE, Scene, icon_place, page};

const TICK: Duration = Duration::from_millis(100);

/// Stands in for the disk: each file by its name.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<HashMap<PathBuf, Vec<u8>>>>);

impl Kept {
    fn files(&self) -> MutexGuard<'_, HashMap<PathBuf, Vec<u8>>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn add(&self, kind: &str, now: NaiveDateTime, extension: &str, contents: Vec<u8>) -> PathBuf {
        let mut files = self.files();
        let path = free_path(Path::new(""), kind, now, extension, |path| files.contains_key(path));
        files.insert(path.clone(), contents);
        path
    }
}

fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

fn shoot(capture: &dyn Capture, displays: &[Display], target: Target, kept: &Kept) -> Result<Saved, String> {
    let shot = take(capture, displays, target).map_err(|fault| fault.to_string())?;
    let mut contents = Vec::new();
    encode_png(&mut contents, &shot).map_err(|error| format!("It couldn't be made: {error}"))?;
    Ok(Saved { path: kept.add("Screenshot", now(), "png", contents), thumb: Thumb::new(shot.picture) })
}

/// Takes a frame at a time between other things, as a page has no thread to record on.
struct Recording {
    capture: Arc<dyn Capture>,
    plan: Plan,
    file: GifFile<Vec<u8>>,
    started: Instant,
    due: Duration,
    newest: Canvas,
}

impl Recording {
    fn new(capture: Arc<dyn Capture>, plan: Plan) -> Result<Recording, String> {
        let (width, height) = plan.size();
        let file = GifFile::new(Vec::new(), width, height).map_err(|error| error.to_string())?;
        let newest = Canvas::new(plan.area.width, plan.area.height);
        Ok(Recording { capture, plan, file, started: Instant::now(), due: Duration::ZERO, newest })
    }

    /// How long to wait before the next.
    fn take_frame(&mut self) -> Result<Duration, String> {
        let at = self.started.elapsed();
        let picture = self.capture.area(self.plan.display, &self.plan.area).map_err(|fault| fault.to_string())?;
        self.newest.draw(|painter| painter.picture(&picture, Point::ZERO));
        let (width, height) = self.plan.size();
        self.file.push(&stretch(picture, width, height), at).map_err(|error| error.to_string())?;
        let every = Duration::from_secs(1) / self.plan.fps.max(1);
        let now = self.started.elapsed();
        self.due = (self.due + every).max(now.saturating_sub(every));
        Ok(self.due.saturating_sub(now))
    }

    fn finish(self, kept: &Kept) -> Result<Option<Saved>, String> {
        let end = self.started.elapsed().min(self.plan.limit);
        let (contents, _) = self.file.finish(end).map_err(|error| error.to_string())?;
        let thumb = first_frame(contents.as_slice()).map(Thumb::new).ok_or("The recording came back empty.")?;
        Ok(Some(Saved { path: kept.add("Recording", now(), "gif", contents), thumb }))
    }
}

struct Page {
    app: App,
    post: Handle<Msg>,
    kept: Kept,
    size: Size,
    backdrop: Canvas,
    counting: Option<(u64, Instant)>,
    recording: Option<Recording>,
    was: Stage,
}

impl Page {
    fn new(post: Handle<Msg>) -> Page {
        let size = Size::new(1.0, 1.0);
        let mut app = App::new(Arc::new(Fake::filling(size)), Settings::default(), PathBuf::new());
        app.in_page = true;
        let backdrop = Canvas::new(1, 1);
        Page { app, post, kept: Kept::default(), size, backdrop, counting: None, recording: None, was: Stage::Hidden }
    }

    /// Makes the desktop as large as the page.
    fn fit(&mut self, size: Size) -> bool {
        if size == self.size || size.width < 1.0 || size.height < 1.0 {
            return false;
        }
        self.size = size;
        self.app.capture = Arc::new(Fake::filling(size));
        self.app.displays = self.app.capture.displays();
        let Some(display) = self.app.displays.first() else { return false };
        let Rect { x, y, width, height } = icon_place(size);
        let density = display.density();
        self.app.icon = Some(Rect::new(x * density, y * density, width * density, height * density));
        if let Ok(picture) = self.app.capture.display(display.id) {
            self.backdrop = Canvas::new(picture.width, picture.height);
            self.backdrop.draw(|painter| painter.picture(&picture, Point::ZERO));
        }
        if matches!(self.app.stage, Stage::Select { .. } | Stage::Windows { .. }) {
            self.pass(Msg::Cancel);
        }
        true
    }

    fn fit_to(&mut self, ui: &mut Ui<Msg>) -> bool {
        ui.rect_of(PAGE).is_some_and(|rect| self.fit(rect.size()))
    }

    fn pass(&mut self, message: Msg) {
        for effect in self.app.update(message) {
            self.perform(effect);
        }
    }

    fn count(&self, run: u64) {
        self.post.send_after(TICK, Msg::Tick { run, elapsed: Duration::ZERO });
    }

    fn take_frame(&mut self) -> Option<Duration> {
        let recording = self.recording.as_mut()?;
        let at = recording.started.elapsed();
        if at >= recording.plan.limit {
            self.finish();
            return Some(at);
        }
        match recording.take_frame() {
            Ok(wait) => self.post.send_after(wait, Msg::Progress(Duration::ZERO)),
            Err(why) => {
                self.recording = None;
                self.post.send(Msg::Recorded(Err(why)));
            }
        }
        Some(at)
    }

    fn finish(&mut self) {
        if let Some(recording) = self.recording.take() {
            let kept = self.kept.clone();
            self.post.work(move || Msg::Recorded(recording.finish(&kept)));
        }
    }

    fn perform(&mut self, effect: Effect) {
        match effect {
            Effect::StartClock(run) => {
                self.counting = Some((run, Instant::now()));
                self.count(run);
            }
            Effect::StopClock => self.counting = None,
            Effect::Shoot(target) => {
                let (capture, displays) = (self.app.capture.clone(), self.app.displays.clone());
                let kept = self.kept.clone();
                self.post.work(move || Msg::Shot(shoot(&*capture, &displays, target, &kept)));
            }
            Effect::Record(plan) => match Recording::new(self.app.capture.clone(), plan) {
                Ok(recording) => {
                    self.recording = Some(recording);
                    self.post.send(Msg::Progress(Duration::ZERO));
                }
                Err(why) => self.post.send(Msg::Recorded(Err(why))),
            },
            Effect::StopRecording => self.finish(),
            Effect::DiscardRecording => {
                self.recording = None;
                self.post.send(Msg::Recorded(Ok(None)));
            }
            Effect::Save => {
                let recent = &self.app.settings.recent;
                self.kept.files().retain(|path, _| recent.contains(path));
            }
            Effect::Reveal(path) => self.download(&path),
            Effect::Load(_)
            | Effect::Copy(_)
            | Effect::PickFolder(_)
            | Effect::AskPermission
            | Effect::OpenPermission
            | Effect::Quit => {}
        }
    }

    fn download(&self, path: &Path) {
        let contents = self.kept.files().get(path).cloned();
        let Some((waker, contents)) = self.post.waker().zip(contents) else { return };
        let post = self.post.clone();
        Dialog::new().name(path.to_string_lossy()).save(waker, contents, move |saved| {
            if let Err(error) = saved {
                post.send(Msg::Told(Err(format!("It couldn't be downloaded: {error}"))));
            }
        });
    }
}

impl Shown for Page {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        let filmed = self.recording.as_ref().map(|recording| (&recording.newest, recording.plan));
        page(&self.app, &Scene { size: self.size, backdrop: &self.backdrop, filmed })
    }

    fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
        let message = match message {
            Msg::Tick { run, .. } => {
                let Some((_, since)) = self.counting.filter(|(counting, _)| *counting == run) else { return };
                self.count(run);
                Msg::Tick { run, elapsed: since.elapsed() }
            }
            Msg::Progress(_) => match self.take_frame() {
                Some(at) => Msg::Progress(at),
                None => return,
            },
            other => other,
        };
        self.pass(message);
    }

    fn show(&mut self, ui: &mut Ui<Msg>) {
        ui.set_root(self.view());
        if self.fit_to(ui) {
            ui.set_root(self.view());
        }
        let opened = self.app.stage == Stage::Panel && self.was != Stage::Panel;
        self.was = self.app.stage.clone();
        if opened {
            // The hint of what has the focus would be over the panel from the start.
            ui.set_focus(None);
        }
        if matches!(self.app.stage, Stage::Select { .. }) {
            focus_confirm(ui);
        }
    }

    fn opened(&mut self, ui: &mut Ui<Msg>) {
        ui.set_hints(Some(Hints::default()));
        self.pass(Msg::Tray(None));
    }

    fn idle(&mut self, ui: &mut Ui<Msg>) -> bool {
        self.fit_to(ui)
    }
}

#[cfg(target_arch = "wasm32")]
pub fn run() -> Result<(), RunError> {
    let window = Window { title: "Screenshot".to_owned(), ..Window::default() };
    run_app(window, |handle, _window| Page::new(handle))
}

#[cfg(test)]
mod tests;
