use std::env;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use guipui::file::File;
use guipui_window::app::Handle;
use guipui_window::dialog::Dialog;

use crate::app::{App, Msg, News, Purpose};
use crate::document::Document;
use crate::export::disk::export;
use crate::export::{Kind, Order, Watch};
use crate::format::{Project, encode};
use crate::playback::due;
use crate::unfinished::Unfinished;

pub const BROWSER: bool = false;
pub const KINDS: &[Kind] = &[Kind::Mp4, Kind::Mov, Kind::Gif];
const GLANCE: Duration = Duration::from_millis(100);
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const RATE: u16 = 12;

pub fn first() -> App {
    let mut app = App::new(Document::new(WIDTH, HEIGHT, RATE));
    if let Some(path) = env::args_os().nth(1) {
        app.update(Msg::OpenFile(File::at(path)));
    }
    app
}

pub fn choose_place(dialog: Dialog, purpose: Purpose, _name: &str, handle: &Handle<Msg>) {
    let Some(waker) = handle.waker() else { return };
    let handle = handle.clone();
    dialog.save_place(waker, move |path| handle.send(Msg::News(News::Picked { purpose, file: path.map(File::at) })));
}

pub fn save(project: &Project, path: &Path) -> Result<(), String> {
    let put = || {
        let unfinished = Unfinished::new(path)?;
        fs::write(unfinished.path(), encode(project))?;
        unfinished.keep()
    };
    put().map_err(|error| error.to_string())
}

pub struct Work {
    handle: Handle<Msg>,
    playing: Arc<AtomicU64>,
    exporting: Option<(Arc<Watch>, JoinHandle<()>)>,
    saving: Option<JoinHandle<()>>,
}

impl Work {
    pub fn new(handle: Handle<Msg>) -> Work {
        Work { handle, playing: Arc::default(), exporting: None, saving: None }
    }

    fn background(&self, work: impl FnOnce() -> News + Send + 'static) -> JoinHandle<()> {
        let handle = self.handle.clone();
        thread::spawn(move || handle.send(Msg::News(work())))
    }

    pub fn save(&mut self, project: Project, file: File) {
        // One at a time, so an earlier save can't land on top of a later one.
        let earlier = self.saving.take();
        self.saving = Some(self.background(move || {
            earlier.map(JoinHandle::join);
            let result = file.path().ok_or_else(|| "It has nowhere to go.".to_owned());
            News::Saved { result: result.and_then(|path| save(&project, path)), document: project.document, file }
        }));
    }

    pub fn export(&mut self, order: Order, watch: Arc<Watch>) {
        let watched = watch.clone();
        let running = self.background(move || News::Exported { result: export(&order, &watched), file: order.file });
        self.exporting = Some((watch, running));
        self.tick();
    }

    pub fn play(&mut self, started: Instant, rate: u16) {
        let mine = self.playing.fetch_add(1, Ordering::Relaxed) + 1;
        let (playing, handle) = (self.playing.clone(), self.handle.clone());
        thread::spawn(move || {
            let mut tick = 1;
            while playing.load(Ordering::Relaxed) == mine {
                thread::sleep(due(started, tick, rate).saturating_duration_since(Instant::now()));
                handle.wake();
                tick += 1;
            }
        });
    }

    pub fn stop_playing(&mut self) {
        self.playing.fetch_add(1, Ordering::Relaxed);
    }

    /// Looks again soon, for as long as there's an export to show the progress of.
    pub fn tick(&mut self) {
        if self.exporting.as_ref().is_some_and(|(_, running)| !running.is_finished()) {
            self.handle.send_after(GLANCE, Msg::News(News::Tick));
        }
    }

    pub fn close(&mut self) {
        self.stop_playing();
        if let Some(saving) = self.saving.take() {
            saving.join().ok();
        }
        if let Some((watch, running)) = self.exporting.take() {
            watch.cancel();
            running.join().ok();
        }
    }
}
