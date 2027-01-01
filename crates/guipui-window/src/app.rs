//! `App`, which most applications are, and `run_app`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
use std::time::Duration;

use guipui::element::Element;
use guipui::file::File;
use guipui::geometry::Size;
use guipui::paint::image::ImageId;
use guipui::platform::Preferences;
use guipui::ui::Ui;

#[cfg(not(target_arch = "wasm32"))]
use crate::address::Address;
use crate::held::{Input, Moves};
use crate::link::Link;
use crate::multi_window::Windows;
use crate::pad::Pad;
use crate::started::Started;
#[cfg(feature = "tray")]
use crate::tray::TrayEvent;
#[cfg(target_arch = "wasm32")]
use crate::web;
#[cfg(target_arch = "wasm32")]
use crate::web::address::Address;
use crate::{Closing, Hooks, Parts, RawInput, Request, RunError, Showing, Viewport, Waker, Window, start};

/// An application: what it knows, what it shows of that, and what it does about each message. Only `view` and `update`
/// are needed, and the rest say when something else happens.
pub trait App: 'static {
    type Message: Clone + Send + 'static;

    /// The whole interface, as it should be now.
    fn view(&self) -> Element<Self::Message>;

    /// Changes the application for a message. `view` is asked again after it.
    fn update(&mut self, message: Self::Message, ui: &mut Ui<Self::Message>);

    /// Called after each message and whatever else could change what's shown. One that does more as it's shown, or
    /// that's sometimes left as it was, has its own.
    fn show(&mut self, ui: &mut Ui<Self::Message>) {
        ui.set_root(self.view());
    }

    /// Once, before anything else is heard.
    fn opened(&mut self, _ui: &mut Ui<Self::Message>) {}

    /// Runs `idle` at least this often. Asked again each time anything happens, so it can be often while something moves
    /// and never otherwise.
    fn tick(&self) -> Option<Duration> {
        None
    }

    /// Called once anything has happened, and as often as `tick` says. Returns whether to `show` what's new.
    fn idle(&mut self, _ui: &mut Ui<Self::Message>) -> bool {
        false
    }

    /// When `frame` is called. Asked again each time anything happens, so a game that's over or paused costs nothing until
    /// someone does something.
    fn moves(&self) -> Moves {
        Moves::Never
    }

    /// The main window is about to show another frame, this many seconds after the last, and no more than a tenth. After a
    /// rest it's a sixtieth at most. Not called while nobody can see the window. Returns whether to `show` what's new: an
    /// interface that stays as it was while a scene moves costs less if it isn't made again. `Steps` makes steps of one length
    /// of it, and `input` is what's held.
    fn frame(&mut self, _seconds: f32, _input: &mut Input, _ui: &mut Ui<Self::Message>) -> bool {
        false
    }

    /// Messages from somewhere that gives them out when asked, as an MCP server does. A `Handle` is simpler.
    fn incoming(&mut self, _ui: &mut Ui<Self::Message>) -> Vec<Self::Message> {
        Vec::new()
    }

    /// A file was dropped where nothing in the interface takes one.
    fn dropped(&mut self, _file: File, _ui: &mut Ui<Self::Message>) {}

    /// The user is closing the window, or quitting. Returns false to stay open.
    fn close_requested(&mut self, _why: Closing, _ui: &mut Ui<Self::Message>) -> bool {
        true
    }

    /// Once, as it closes.
    fn closing(&mut self, _ui: &mut Ui<Self::Message>) {}

    /// Told as the window opens and as they change, for one that keeps its own theme.
    fn preferences(&mut self, _preferences: &Preferences) -> Option<Self::Message> {
        None
    }

    /// A link into the application was followed: a page's address as it opens or the browser goes back, where Android's
    /// Back goes, or one with your own scheme. The front page is an empty one.
    fn link(&mut self, _link: &Link, _ui: &mut Ui<Self::Message>) {}

    /// Another copy was started while this one is the `Window::only_copy`, perhaps with files to open. One started by a
    /// link of your own scheme is told to `link` instead.
    fn started_again(&mut self, _started: &Started, _ui: &mut Ui<Self::Message>) {}

    /// How large the main window's interface is, before it's first drawn and before it's drawn at another size. Returns
    /// whether to `show` what's new, as when one that's narrow is laid out in another way.
    fn resized(&mut self, _size: Size, _ui: &mut Ui<Self::Message>) -> bool {
        false
    }

    /// It was hidden, minimised, covered or left, or came back, so what's costly can wait until someone sees it.
    fn showing(&mut self, _showing: Showing, _ui: &mut Ui<Self::Message>) {}

    /// Where it is now, as `link` would be told to come back here. A browser shows it as the page's address, and what
    /// changes the path is a step to go back over, there and for Android's Back. Asked after anything happens.
    fn address(&self) -> Option<Link> {
        None
    }

    /// Told as controllers come, go and are used. Returns true to keep them from moving the focus and pressing things.
    fn pads(&mut self, _pads: &[Pad], _ui: &mut Ui<Self::Message>) -> bool {
        false
    }

    /// Every key and button before the interface has it. Returns true to keep it from the interface. This alone isn't
    /// followed by `show`, as the pointer moves often, except when that's `RawInput::Held`.
    fn raw(&mut self, _input: &RawInput, _ui: &mut Ui<Self::Message>) -> bool {
        false
    }

    /// Called along with `idle`, to open and close others.
    fn windows(&mut self, _windows: &mut Windows<Self::Message>) {}

    /// Asked once, as it starts.
    fn viewports(&mut self) -> Vec<(ImageId, Box<dyn Viewport>)> {
        Vec::new()
    }

    /// The tray's icon was pressed, if it has no menu or `Tray::hears_presses`, or the system wouldn't show it.
    #[cfg(feature = "tray")]
    fn tray(&mut self, _event: TrayEvent, _ui: &mut Ui<Self::Message>) {}
}

/// Sends an application messages from any thread, and wakes it to hear them.
pub struct Handle<M> {
    sender: Sender<M>,
    waker: Option<Waker>,
}

impl<M> Clone for Handle<M> {
    fn clone(&self) -> Handle<M> {
        Handle { sender: self.sender.clone(), waker: self.waker.clone() }
    }
}

impl<M> Handle<M> {
    pub(crate) fn new(waker: Option<Waker>) -> (Handle<M>, Receiver<M>) {
        let (sender, receiver) = channel();
        (Handle { sender, waker }, receiver)
    }

    /// One with no window, for a test, and what's sent through it.
    pub fn apart() -> (Handle<M>, Receiver<M>) {
        Handle::new(None)
    }

    /// Does nothing once the application has closed.
    pub fn send(&self, message: M) {
        self.sender.send(message).ok();
        self.wake();
    }

    /// Has `idle` and `incoming` run.
    pub fn wake(&self) {
        if let Some(waker) = &self.waker {
            waker.wake();
        }
    }

    /// Asks something of the main window.
    pub fn request(&self, request: Request) {
        if let Some(waker) = &self.waker {
            waker.request(request);
        }
    }

    pub fn waker(&self) -> Option<&Waker> {
        self.waker.as_ref()
    }
}

impl<M: Send + 'static> Handle<M> {
    /// Does something slow without holding up the window, and sends what came of it. A browser has no threads, so there
    /// the page waits, but not before it has drawn what led to this.
    pub fn work(&self, work: impl FnOnce() -> M + Send + 'static) {
        self.after(Duration::ZERO, work);
    }

    pub fn send_after(&self, wait: Duration, message: M) {
        self.after(wait, move || message);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn after(&self, wait: Duration, work: impl FnOnce() -> M + Send + 'static) {
        let handle = self.clone();
        thread::spawn(move || {
            thread::sleep(wait);
            handle.send(work());
        });
    }

    #[cfg(target_arch = "wasm32")]
    fn after(&self, wait: Duration, work: impl FnOnce() -> M + Send + 'static) {
        let handle = self.clone();
        web::later(wait, move || handle.send(work()));
    }
}

/// Runs an application until its window closes. `make` is given a handle to it, and can change the window to suit what
/// was made, as with a theme that was saved. Whether it's in the dock is settled by then.
///
/// ```no_run
/// use guipui::element::{Element, column, text};
/// use guipui::ui::Ui;
/// use guipui_window::app::{App, Handle, run_app};
/// use guipui_window::{RunError, Window};
///
/// struct Counter {
///     count: u32,
/// }
///
/// #[derive(Clone)]
/// struct More;
///
/// impl App for Counter {
///     type Message = More;
///
///     fn view(&self) -> Element<More> {
///         column().child(text(format!("{}", self.count))).on_press(More)
///     }
///
///     fn update(&mut self, _more: More, _ui: &mut Ui<More>) {
///         self.count += 1;
///     }
/// }
///
/// fn main() -> Result<(), RunError> {
///     run_app(Window::default(), |_handle: Handle<More>, _window| Counter { count: 0 })
/// }
/// ```
pub fn run_app<Own: App>(
    window: Window,
    make: impl FnOnce(Handle<Own::Message>, &mut Window) -> Own,
) -> Result<(), RunError> {
    start(window, move |waker, window| {
        let (handle, sent) = Handle::new(Some(waker));
        parts(Rc::new(RefCell::new(make(handle, window))), sent)
    })
}

/// Whatever is heard first opens the application, at the link it was started with.
struct Opening<First> {
    opened: Cell<bool>,
    first: First,
}

impl<First: Fn() -> Option<Link>> Opening<First> {
    /// Whether it wasn't open yet.
    fn open<Own: App>(&self, app: &mut Own, ui: &mut Ui<Own::Message>) -> bool {
        let opens = !self.opened.replace(true);
        if opens {
            app.opened(ui);
            if let Some(link) = (self.first)() {
                app.link(&link, ui);
            }
        }
        opens
    }
}

pub(crate) fn parts<Own: App>(app: Rc<RefCell<Own>>, sent: Receiver<Own::Message>) -> Parts<Own::Message> {
    parts_from(app, sent, || Address::default().first())
}

fn parts_from<Own: App>(
    app: Rc<RefCell<Own>>,
    sent: Receiver<Own::Message>,
    first: impl Fn() -> Option<Link> + 'static,
) -> Parts<Own::Message> {
    let root = app.borrow().view();
    let viewports = app.borrow_mut().viewports();
    let own = || app.clone();
    let (updated, idling, asking, dropped, asked, closing) = (own(), own(), own(), own(), own(), own());
    let (preferred, padded, raw, windows) = (own(), own(), own(), own());
    #[cfg(feature = "tray")]
    let tray = own();
    let (moving, framed) = (own(), own());
    let (linked, again, ticking, seeing, fitted) = (own(), own(), own(), own(), own());
    let opening = Rc::new(Opening { opened: Cell::new(false), first });
    let (idled, reopened, shown, sized) = (opening.clone(), opening.clone(), opening.clone(), opening.clone());
    let mut address = Address::default();
    let hooks = Hooks {
        each_frame: None,
        moves: Some(Box::new(move || moving.borrow().moves())),
        frame: Some(Box::new(move |ui, seconds, input| {
            let mut app = framed.borrow_mut();
            if app.frame(seconds, input, ui) {
                app.show(ui);
            }
        })),
        idle: Some(Box::new(move |ui| {
            let mut app = idling.borrow_mut();
            let first = idled.open(&mut *app, ui);
            if app.idle(ui) || first {
                app.show(ui);
            }
            if let Some(now) = app.address() {
                address.show(now);
            }
        })),
        tick: Some(Box::new(move || ticking.borrow().tick())),
        incoming: Some(Box::new(move |ui| {
            let mut messages: Vec<_> = sent.try_iter().collect();
            messages.extend(asking.borrow_mut().incoming(ui));
            messages
        })),
        close_requested: Some(Box::new(move |ui, why| {
            let mut app = asked.borrow_mut();
            let closes = app.close_requested(why, ui);
            app.show(ui);
            closes
        })),
        closing: Some(Box::new(move |ui| closing.borrow_mut().closing(ui))),
        dropped: Some(Box::new(move |ui, file| {
            let mut app = dropped.borrow_mut();
            app.dropped(file, ui);
            app.show(ui);
        })),
        windows: Some(Box::new(move |shown| windows.borrow_mut().windows(shown))),
        #[cfg(feature = "tray")]
        tray: Some(Box::new(move |ui, event| {
            let mut app = tray.borrow_mut();
            app.tray(event, ui);
            app.show(ui);
        })),
        raw: Some(Box::new(move |ui, input| {
            let mut app = raw.borrow_mut();
            let kept = app.raw(input, ui);
            if matches!(input, RawInput::Held(_)) {
                app.show(ui);
            }
            kept
        })),
        pads: Some(Box::new(move |ui, pads| {
            let mut app = padded.borrow_mut();
            let kept = app.pads(pads, ui);
            app.show(ui);
            kept
        })),
        preferences: Some(Box::new(move |now| preferred.borrow_mut().preferences(now))),
        link: Some(Box::new(move |ui, link| {
            let mut app = linked.borrow_mut();
            if !opening.opened.replace(true) {
                app.opened(ui);
            }
            app.link(link, ui);
            app.show(ui);
        })),
        started_again: Some(Box::new(move |ui, started| {
            let mut app = again.borrow_mut();
            reopened.open(&mut *app, ui);
            app.started_again(started, ui);
            app.show(ui);
        })),
        resized: Some(Box::new(move |ui, size| {
            let mut app = fitted.borrow_mut();
            let first = sized.open(&mut *app, ui);
            let shows = app.resized(size, ui) || first;
            if shows {
                app.show(ui);
            }
            shows
        })),
        showing: Some(Box::new(move |ui, showing| {
            let mut app = seeing.borrow_mut();
            shown.open(&mut *app, ui);
            app.showing(showing, ui);
            app.show(ui);
        })),
        viewports,
    };
    let on_message = move |ui: &mut Ui<Own::Message>, message| {
        let mut app = updated.borrow_mut();
        app.update(message, ui);
        app.show(ui);
    };
    Parts { root, on_message: Box::new(on_message), hooks }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use guipui::element::{Element, column, text};
    use guipui::geometry::Size;
    use guipui::ui::Ui;

    use super::{App, Handle, parts, parts_from};
    use crate::link::Link;
    use crate::started::Started;
    use crate::{Hooks, Showing};

    #[derive(Clone)]
    enum Msg {
        Add(u32),
    }

    struct Counter {
        count: u32,
        watched: bool,
    }

    impl App for Counter {
        type Message = Msg;

        fn view(&self) -> Element<Msg> {
            column().child(text(format!("{} {}", self.count, self.watched)))
        }

        fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
            let Msg::Add(more) = message;
            self.count += more;
        }

        fn opened(&mut self, _ui: &mut Ui<Msg>) {
            self.watched = true;
        }

        fn link(&mut self, link: &Link, _ui: &mut Ui<Msg>) {
            self.count = link.segment(1).and_then(|count| count.parse().ok()).unwrap_or_default();
        }
    }

    #[test]
    fn work_and_timers_send_what_came_of_them() {
        let (handle, sent) = Handle::apart();
        handle.send_after(Duration::from_millis(50), "later");
        handle.work(|| "worked");
        let patience = Duration::from_secs(10);
        assert_eq!([sent.recv_timeout(patience), sent.recv_timeout(patience)], [Ok("worked"), Ok("later")]);
    }

    #[test]
    fn a_link_that_comes_first_finds_it_opened() {
        let (_handle, sent) = Handle::apart();
        let mut made = parts(Rc::new(RefCell::new(Counter { count: 1, watched: false })), sent);
        let mut ui = Ui::new(Size::new(100.0, 100.0), made.root);
        made.hooks.link.as_mut().unwrap()(&mut ui, &Link::new("count/7"));
        assert_eq!(ui.visible_texts(), ["7 true"]);
        made.hooks.idle.as_mut().unwrap()(&mut ui);
        assert_eq!(ui.visible_texts(), ["7 true"]);
    }

    #[test]
    fn it_opens_at_the_link_it_started_with_whatever_is_heard_first() {
        let size = Size::new(100.0, 100.0);
        type Hears = fn(&mut Hooks<Msg>, &mut Ui<Msg>);
        let first: [Hears; 4] = [
            |hooks, ui| hooks.idle.as_mut().unwrap()(ui),
            |hooks, ui| assert!(hooks.resized.as_mut().unwrap()(ui, Size::new(100.0, 100.0))),
            |hooks, ui| hooks.showing.as_mut().unwrap()(ui, Showing::AT_FIRST),
            |hooks, ui| hooks.started_again.as_mut().unwrap()(ui, &Started::default()),
        ];
        for hears in first {
            let (_handle, sent) = Handle::apart();
            let app = Rc::new(RefCell::new(Counter { count: 1, watched: false }));
            let mut made = parts_from(app, sent, || Some(Link::new("count/7")));
            let mut ui = Ui::new(size, made.root);
            hears(&mut made.hooks, &mut ui);
            assert_eq!(ui.visible_texts(), ["7 true"]);
            (made.on_message)(&mut ui, Msg::Add(1));
            made.hooks.idle.as_mut().unwrap()(&mut ui);
            assert_eq!(ui.visible_texts(), ["8 true"], "it's only followed once");
        }
    }

    #[test]
    fn messages_from_another_thread_reach_the_view() {
        let (handle, sent) = Handle::apart();
        let mut made = parts(Rc::new(RefCell::new(Counter { count: 1, watched: false })), sent);
        let mut ui = Ui::new(Size::new(100.0, 100.0), made.root);
        assert_eq!(ui.visible_texts(), ["1 false"]);
        made.hooks.idle.as_mut().unwrap()(&mut ui);
        assert_eq!(ui.visible_texts(), ["1 true"]);
        let other = handle.clone();
        std::thread::spawn(move || other.send(Msg::Add(5))).join().unwrap();
        for message in made.hooks.incoming.as_mut().unwrap()(&mut ui) {
            (made.on_message)(&mut ui, message);
        }
        assert_eq!(ui.visible_texts(), ["6 true"]);
        drop(made.hooks);
        handle.send(Msg::Add(1));
    }
}
