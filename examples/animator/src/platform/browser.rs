use std::sync::Arc;
use std::time::Duration;

use guipui::file::File;
use guipui_window::app::Handle;
use guipui_window::dialog::Dialog;
use web_time::Instant;

use crate::app::{App, Msg, News, Purpose};
use crate::export::gif::Maker;
use crate::export::{Kind, Order, Stopped, Watch};
use crate::format::{Project, encode};
use crate::playback::due;
use crate::sample::bounce;

pub const BROWSER: bool = true;
pub const KINDS: &[Kind] = &[Kind::Gif];
/// Timers count whole milliseconds, and one that's early would find the same frame still showing.
const SPARE: Duration = Duration::from_millis(1);
const LINES: usize = 2;

pub fn first() -> App {
    let mut app = App::new(bounce());
    app.file = Some(File::held("Bounce.flipbook", []));
    app.layer = LINES;
    app.update(Msg::TogglePlay);
    app
}

/// A download only has a name, and it's for the browser to say where it goes.
pub fn choose_place(_dialog: Dialog, purpose: Purpose, name: &str, handle: &Handle<Msg>) {
    handle.send(Msg::News(News::Picked { purpose, file: Some(File::held(name, [])) }));
}

struct Making {
    maker: Maker<Vec<u8>>,
    watch: Arc<Watch>,
    file: File,
}

pub struct Work {
    handle: Handle<Msg>,
    playing: Option<(Instant, u16)>,
    making: Option<Making>,
    waiting: bool,
}

impl Work {
    pub fn new(handle: Handle<Msg>) -> Work {
        Work { handle, playing: None, making: None, waiting: false }
    }

    fn download(
        &self,
        file: File,
        contents: Vec<u8>,
        told: impl FnOnce(File, Result<(), String>) -> News + Send + 'static,
    ) {
        let Some(waker) = self.handle.waker() else { return };
        let handle = self.handle.clone();
        Dialog::new().name(file.name()).save(waker, contents, move |saved| {
            handle.send(Msg::News(told(file, saved.map(drop).map_err(|problem| problem.to_string()))));
        });
    }

    pub fn save(&mut self, project: Project, file: File) {
        let contents = encode(&project);
        self.download(file, contents, move |file, result| News::Saved { result, document: project.document, file });
    }

    pub fn export(&mut self, order: Order, watch: Arc<Watch>) {
        match Maker::new(order.document, order.percent, Vec::new()) {
            Ok(maker) => self.making = Some(Making { maker, watch, file: order.file }),
            Err(stopped) => self.exported(order.file, Err(stopped)),
        }
        self.tick_after(Duration::ZERO);
    }

    fn exported(&self, file: File, result: Result<(), Stopped>) {
        self.handle.send(Msg::News(News::Exported { file, result }));
    }

    /// Makes one frame, so that the page can show how far it has got and be told to stop.
    fn make_more(&mut self, mut making: Making) {
        match making.maker.step(&making.watch) {
            Ok(true) => {
                self.making = Some(making);
                self.tick_after(Duration::ZERO);
            }
            Ok(false) => match making.maker.finish() {
                Ok(contents) => {
                    self.download(making.file, contents, |file, result| News::Exported {
                        result: result.map_err(Stopped::Failed),
                        file,
                    });
                }
                Err(stopped) => self.exported(making.file, Err(stopped)),
            },
            Err(stopped) => self.exported(making.file, Err(stopped)),
        }
    }

    pub fn play(&mut self, started: Instant, rate: u16) {
        self.playing = Some((started, rate));
        self.keep_time();
    }

    fn keep_time(&mut self) {
        let Some((started, rate)) = self.playing else { return };
        let now = Instant::now();
        let passed = now.duration_since(started).as_secs_f64() * f64::from(rate);
        let next = due(started, passed as u64 + 1, rate);
        self.tick_after(next.saturating_duration_since(now) + SPARE);
    }

    fn tick_after(&mut self, wait: Duration) {
        if !self.waiting {
            self.waiting = true;
            self.handle.send_after(wait, Msg::News(News::Tick));
        }
    }

    pub fn stop_playing(&mut self) {
        self.playing = None;
    }

    pub fn tick(&mut self) {
        self.waiting = false;
        self.keep_time();
        if let Some(making) = self.making.take() {
            self.make_more(making);
        }
    }

    pub fn close(&mut self) {}
}
