//! Runs a whole application in a test, with no window: what it does as it opens, hears of messages, is asked to close and
//! asks of its window all happen as they would.

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use guipui::event::Response;
use guipui::file::File;
use guipui::geometry::Size;
use guipui::ui::Ui;

use crate::app::{App, Handle, parts};
use crate::link::Link;
use crate::started::Started;
use crate::{Closing, Parts, Request, Waker, Wakes, Window};

const FRAME: f32 = 1.0 / 60.0;
const PATIENCE: Duration = Duration::from_secs(10);

/// ```
/// use guipui::element::{Element, row, text};
/// use guipui::geometry::Size;
/// use guipui::ui::Ui;
/// use guipui_window::Request;
/// use guipui_window::app::{App, Handle};
/// use guipui_window::bench::Bench;
///
/// struct Notes {
///     handle: Handle<&'static str>,
/// }
///
/// impl App for Notes {
///     type Message = &'static str;
///
///     fn view(&self) -> Element<&'static str> {
///         row().child(text("Save").key("save").on_press("Saved"))
///     }
///
///     fn update(&mut self, message: &'static str, _ui: &mut Ui<&'static str>) {
///         self.handle.request(Request::Title(message.to_owned()));
///     }
/// }
///
/// let mut bench = Bench::new(Size::new(300.0, 200.0), |handle, _window| Notes { handle });
/// bench.act(|ui| ui.click_key("save"));
/// assert_eq!(bench.requests(), [Request::Title("Saved".to_owned())]);
/// ```
pub struct Bench<Own: App> {
    pub ui: Ui<Own::Message>,
    /// As the application left it once it was made.
    pub window: Window,
    app: Rc<RefCell<Own>>,
    parts: Parts<Own::Message>,
    asked: Receiver<Request>,
}

impl<Own: App> Bench<Own> {
    /// `make` is as for `run_app`.
    pub fn new(size: Size, make: impl FnOnce(Handle<Own::Message>, &mut Window) -> Own) -> Bench<Own> {
        let (ask, asked) = channel();
        let (handle, sent) = Handle::new(Some(Waker(Wakes::Bench(ask))));
        let mut window = Window::default();
        let app = Rc::new(RefCell::new(make(handle, &mut window)));
        let parts = parts(app.clone(), sent);
        let ui = Ui::new(size, parts.root.clone());
        let mut bench = Bench { ui, window, app, parts, asked };
        bench.settle();
        bench
    }

    pub fn app(&self) -> Ref<'_, Own> {
        self.app.borrow()
    }

    /// Nothing is shown of a change until something else happens, or `settle`.
    pub fn app_mut(&self) -> RefMut<'_, Own> {
        self.app.borrow_mut()
    }

    /// Does something to the interface, and gives the application what came of it: `bench.act(|ui| ui.type_text("Hi"))`.
    pub fn act(&mut self, act: impl FnOnce(&mut Ui<Own::Message>) -> Response<Own::Message>) {
        let messages = act(&mut self.ui).messages;
        self.send(messages);
    }

    pub fn send(&mut self, messages: impl IntoIterator<Item = Own::Message>) {
        for message in messages {
            (self.parts.on_message)(&mut self.ui, message);
        }
        self.settle();
    }

    /// Lets it do what it does whenever anything has happened, and hear what it was sent, until there's no more.
    pub fn settle(&mut self) {
        loop {
            if let Some(idle) = &mut self.parts.hooks.idle {
                idle(&mut self.ui);
            }
            let arrived = self.parts.hooks.incoming.as_mut().map(|incoming| incoming(&mut self.ui));
            let arrived = arrived.unwrap_or_default();
            if arrived.is_empty() {
                return;
            }
            for message in arrived {
                (self.parts.on_message)(&mut self.ui, message);
            }
        }
    }

    /// Lets time go by for the interface, a frame at a time. What `Handle::send_after` and other threads do takes as long as
    /// it takes: `wait_until` waits for that.
    pub fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME).round() as usize {
            let messages = self.ui.tick(FRAME);
            self.send(messages);
        }
    }

    /// Waits for work on other threads. Panics if it hasn't come to that in ten seconds.
    #[track_caller]
    pub fn wait_until(&mut self, done: impl Fn(&Own) -> bool) {
        let began = Instant::now();
        loop {
            self.settle();
            if done(&self.app()) {
                return;
            }
            assert!(began.elapsed() < PATIENCE, "it didn't come to that in {PATIENCE:?}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// What it has asked of its window since last asked, such as another title or to close.
    pub fn requests(&mut self) -> Vec<Request> {
        self.asked.try_iter().collect()
    }

    /// As when the user closes the window. Returns whether it closed.
    pub fn close(&mut self, why: Closing) -> bool {
        let closes = self.parts.hooks.close_requested.as_mut().is_none_or(|asked| asked(&mut self.ui, why));
        if closes && let Some(closing) = &mut self.parts.hooks.closing {
            closing(&mut self.ui);
        }
        self.settle();
        closes
    }

    pub fn follow(&mut self, link: &Link) {
        if let Some(told) = &mut self.parts.hooks.link {
            told(&mut self.ui, link);
        }
        self.settle();
    }

    pub fn start_again(&mut self, started: &Started) {
        if let Some(told) = &mut self.parts.hooks.started_again {
            told(&mut self.ui, started);
        }
        self.settle();
    }

    /// As when a file is let go of where nothing in the interface takes one.
    pub fn drop_file(&mut self, file: File) {
        if let Some(told) = &mut self.parts.hooks.dropped {
            told(&mut self.ui, file);
        }
        self.settle();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use guipui::element::{Element, column, text};
    use guipui::geometry::Size;
    use guipui::ui::Ui;

    use super::Bench;
    use crate::app::{App, Handle};
    use crate::link::Link;
    use crate::started::Started;
    use crate::{Closing, Request, Window};

    #[derive(Clone)]
    enum Msg {
        Write,
        Saved,
    }

    struct Notes {
        handle: Handle<Msg>,
        did: Vec<String>,
        unsaved: bool,
    }

    impl App for Notes {
        type Message = Msg;

        fn view(&self) -> Element<Msg> {
            column().child(text(self.did.join(" ")).key("did").on_press(Msg::Write))
        }

        fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
            match message {
                Msg::Write => {
                    self.unsaved = true;
                    self.handle.request(Request::Title("Notes *".to_owned()));
                    self.handle.send_after(Duration::from_millis(5), Msg::Saved);
                }
                Msg::Saved => {
                    self.unsaved = false;
                    self.did.push("saved".to_owned());
                }
            }
        }

        fn opened(&mut self, _ui: &mut Ui<Msg>) {
            self.did.push("opened".to_owned());
        }

        fn close_requested(&mut self, _why: Closing, _ui: &mut Ui<Msg>) -> bool {
            self.did.push("asked".to_owned());
            !self.unsaved
        }

        fn closing(&mut self, _ui: &mut Ui<Msg>) {
            self.did.push("closed".to_owned());
        }

        fn link(&mut self, link: &Link, _ui: &mut Ui<Msg>) {
            self.did.extend(link.segments().map(str::to_owned));
        }

        fn started_again(&mut self, started: &Started, _ui: &mut Ui<Msg>) {
            self.did.push(format!("{}", started.folder.display()));
        }
    }

    #[test]
    fn an_application_is_run_as_its_window_would() {
        let mut bench = Bench::new(Size::new(400.0, 200.0), |handle, window: &mut Window| {
            window.title = "Notes".to_owned();
            Notes { handle, did: Vec::new(), unsaved: false }
        });
        assert_eq!((bench.window.title.as_str(), bench.ui.visible_texts()), ("Notes", vec!["opened".to_owned()]));
        bench.act(|ui| ui.click_key("did"));
        assert_eq!(bench.requests(), [Request::Title("Notes *".to_owned())]);
        assert_eq!(bench.requests(), []);
        assert!(!bench.close(Closing::Window), "it has something to save");
        bench.wait_until(|notes| !notes.unsaved);
        bench.follow(&Link::new("page"));
        bench.start_again(&Started { arguments: Vec::new(), folder: PathBuf::from("there") });
        assert_eq!(bench.ui.visible_texts(), ["opened asked saved page there"]);
        assert!(bench.close(Closing::Quit));
        assert_eq!(bench.app().did.last().map(String::as_str), Some("closed"));
    }
}
