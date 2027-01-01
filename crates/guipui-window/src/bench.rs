//! Runs a whole application in a test, with no window: what it does as it opens, hears of messages, is asked to close and
//! asks of its window all happen as they would.

use std::cell::{Ref, RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
#[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use guipui::event::{Event, KeyChange, PointerButton, PointerId, PointerKind, Response, steer};
use guipui::file::File;
use guipui::geometry::Size;
use guipui::native::Data;
use guipui::paint::image::{Pixmap, Textures};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui::ui::review::{Problem, together};
use guipui_wgpu::{Renderer, headless};

use crate::app::{App, Handle, parts};
#[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
use crate::dialog::DialogAsked;
use crate::held::{Input, Moves, heed};
use crate::link::Link;
use crate::multi_window::Windows;
use crate::native::{Answer, Called, Hears};
use crate::pad::Pad;
use crate::started::Started;
use crate::steps::after_rest;
use crate::viewport::Shown;
use crate::{
    Asked, Closing, Parts, RawButton, RawInput, RawKey, RawTouch, Request, Showing, VIEWPORT_FORMAT, Waker, Wakes,
    Window,
};

const FRAME: f32 = 1.0 / 60.0;
const PATIENCE: Duration = Duration::from_secs(10);
/// How many times what an interface says of itself may change it before it's taken to go on for ever.
const MOST_ROUNDS: usize = 100;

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
    asked: Receiver<Asked>,
    requests: Vec<Request>,
    calls: VecDeque<Called>,
    hears: HashMap<String, Hears>,
    windows: Windows<Own::Message>,
    fonts: Option<Fonts>,
    told_size: Option<Size>,
    viewports: Vec<Shown>,
    renderer: Option<Renderer>,
    moved: bool,
    unseen: bool,
    input: Input,
    told_pads: Vec<Pad>,
    #[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
    dialogs: VecDeque<DialogAsked>,
}

impl<Own: App> Bench<Own> {
    /// `make` is as for `run_app`. Every letter is taken to be as wide as any other, so that a test is the same on every
    /// computer.
    pub fn new(size: Size, make: impl FnOnce(Handle<Own::Message>, &mut Window) -> Own) -> Bench<Own> {
        Bench::made(size, make, false)
    }

    /// With the fonts its window would have, which `fonts` gives, as for pictures.
    pub fn with_fonts(size: Size, make: impl FnOnce(Handle<Own::Message>, &mut Window) -> Own) -> Bench<Own> {
        Bench::made(size, make, true)
    }

    fn made(size: Size, make: impl FnOnce(Handle<Own::Message>, &mut Window) -> Own, own_fonts: bool) -> Bench<Own> {
        let (ask, asked) = channel();
        let (handle, sent) = Handle::new(Some(Waker(Wakes::Bench(ask))));
        let mut window = Window::default();
        let app = Rc::new(RefCell::new(make(handle, &mut window)));
        let mut parts = parts(app.clone(), sent);
        let viewports = std::mem::take(&mut parts.hooks.viewports);
        let viewports = viewports.into_iter().map(|(id, viewport)| Shown::new(id, viewport)).collect();
        let mut ui = window.shows(Ui::new(size, parts.root.clone()));
        let fonts = own_fonts.then(|| window.load_fonts());
        if let Some(fonts) = &fonts {
            ui = ui.with_measure(fonts.clone());
        }
        let mut bench = Bench {
            ui,
            window,
            app,
            parts,
            asked,
            requests: Vec::new(),
            calls: VecDeque::new(),
            hears: HashMap::new(),
            windows: Windows::apart(fonts.clone()),
            fonts,
            told_size: None,
            viewports,
            renderer: None,
            moved: false,
            unseen: false,
            input: Input::default(),
            told_pads: Vec::new(),
            #[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
            dialogs: VecDeque::new(),
        };
        bench.settle();
        bench
    }

    /// Those of its window, if it was made `with_fonts`.
    pub fn fonts(&self) -> Option<&Fonts> {
        self.fonts.as_ref()
    }

    /// What it looks like, with `scale` pixels to each unit. Needs to have been made `with_fonts`. Viewports are empty in it
    /// until `draw` has been called, and there from then on.
    #[track_caller]
    pub fn picture(&mut self, scale: f32) -> Pixmap {
        let snap = self.ui.pixel_snap();
        if self.ui.scale() != scale {
            self.ui.set_pixel_snap(Some(scale));
        }
        let picture = self.picture_at(scale);
        self.ui.set_pixel_snap(snap);
        picture
    }

    #[track_caller]
    fn picture_at(&mut self, scale: f32) -> Pixmap {
        self.draw_viewports(scale, 0.0);
        let fonts = self.fonts.as_ref().expect("a picture needs a bench made with_fonts");
        let Some(renderer) = &mut self.renderer else { return self.ui.render(scale, fonts, &Textures::new()) };
        let (commands, size) = (self.ui.display_list(), self.ui.size());
        let [width, height] = [size.width, size.height].map(|side| (side * scale).round() as u32);
        let mut picture = renderer.draw_to_pixmap(&commands, fonts, width, height, scale);
        picture.premultiplied = true;
        picture
    }

    /// Calls `App::frame` if anything moves, has the main window's scenes and viewports draw one frame, this many seconds after
    /// the last, and the application hear what they send. A window never has more than a tenth of a second in one frame. As
    /// there, one that isn't shown isn't drawn. Returns whether any goes on moving, or none where there's no GPU, as on many
    /// servers that run tests.
    pub fn draw(&mut self, seconds: f32) -> Option<bool> {
        let moves = self.frame(seconds);
        if self.renderer.is_none() {
            let (device, queue) = headless()?;
            self.renderer = Some(Renderer::new(device, queue, VIEWPORT_FORMAT));
        }
        let moving = self.draw_viewports(self.ui.scale(), seconds);
        self.settle();
        Some(moving || moves)
    }

    fn frame(&mut self, seconds: f32) -> bool {
        let moves = self.goes_on();
        let rested = !std::mem::replace(&mut self.moved, moves);
        if moves && let Some(on_frame) = &mut self.parts.hooks.frame {
            self.input.ready(&mut self.ui);
            on_frame(&mut self.ui, after_rest(seconds, rested), &mut self.input);
            self.input.framed();
            self.settle();
        }
        self.moved = self.goes_on();
        self.moved
    }

    fn moves(&mut self) -> Moves {
        if self.unseen {
            return Moves::Never;
        }
        self.parts.hooks.moves.as_mut().map_or(Moves::Never, |moves| moves())
    }

    fn goes_on(&mut self) -> bool {
        let moves = self.moves();
        self.input.goes_on(moves)
    }

    fn draw_viewports(&mut self, scale: f32, seconds: f32) -> bool {
        let Some(renderer) = &mut self.renderer else { return false };
        let commands = self.ui.display_list();
        let moves = renderer.draw_brought(&commands, scale, seconds);
        self.viewports.iter_mut().fold(moves, |moving, shown| shown.draw(renderer, &commands, scale, seconds) | moving)
    }

    /// The windows it has opened beside its main one, each with a `ui` of its own.
    pub fn windows(&mut self) -> &mut Windows<Own::Message> {
        &mut self.windows
    }

    /// As `act`, in the window of this name. Panics if it isn't open.
    #[track_caller]
    pub fn act_in(&mut self, window: &str, act: impl FnOnce(&mut Ui<Own::Message>) -> Response<Own::Message>) {
        let ui = self.windows.ui(window).unwrap_or_else(|| panic!("no window {window:?} is open"));
        let messages = act(ui).messages;
        self.send(messages);
    }

    /// As when the user closes one of the windows beside the main one.
    pub fn close_window(&mut self, window: &str) {
        let told = self.windows.panes.iter().find(|pane| pane.name == window).and_then(|pane| pane.on_close.clone());
        match told {
            Some(message) => self.send([message]),
            None => {
                self.windows.close(window);
                self.settle();
            }
        }
    }

    /// The application, to look at.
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

    /// Has it take messages, as from a `Handle`.
    pub fn send(&mut self, messages: impl IntoIterator<Item = Own::Message>) {
        for message in messages {
            (self.parts.on_message)(&mut self.ui, message);
        }
        self.settle();
    }

    /// Lets it do what it does whenever anything has happened, and hear what it was sent, until there's no more.
    pub fn settle(&mut self) {
        for _ in 0..MOST_ROUNDS {
            if let Some(idle) = &mut self.parts.hooks.idle {
                idle(&mut self.ui);
            }
            let size = self.ui.size();
            if self.told_size.replace(size) != Some(size)
                && let Some(resized) = &mut self.parts.hooks.resized
            {
                resized(&mut self.ui, size);
            }
            let arrived = self.parts.hooks.incoming.as_mut().map(|incoming| incoming(&mut self.ui));
            let mut arrived = arrived.unwrap_or_default();
            arrived.extend(self.ui.arrivals());
            if let Some(windows) = &mut self.parts.hooks.windows {
                windows(&mut self.windows);
                self.windows.closed.clear();
            }
            for pane in &mut self.windows.panes {
                arrived.extend(pane.ui.arrivals());
            }
            if arrived.is_empty() {
                return;
            }
            for message in arrived {
                (self.parts.on_message)(&mut self.ui, message);
            }
        }
    }

    /// What's wrong with how it's laid out at each of these sizes, and what's there at one and missing at another:
    /// `assert_eq!(bench.review_at([small, large]), [])`. It's as `Ui::review_at`, and the application hears of each size.
    pub fn review_at(&mut self, sizes: impl IntoIterator<Item = Size>) -> Vec<Problem> {
        let own = self.ui.size();
        let mut all = Vec::new();
        for size in sizes {
            self.ui.resize(size);
            self.settle();
            all.push(self.ui.look_over());
        }
        self.ui.resize(own);
        self.settle();
        together(&all)
    }

    /// Lets time go by, a frame at a time, for the interface and for `App::frame`. It needs no GPU. What `Handle::send_after` and other threads do takes as long as
    /// it takes: `wait_until` waits for that.
    pub fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME).round() as usize {
            self.frame(FRAME);
            let messages = self.ui.tick(FRAME);
            self.send(messages);
        }
    }

    /// Has it hear a key, a button, a wheel or a finger as its window would: `App::raw` first, and the interface if that doesn't
    /// keep it. Returns whether it was kept.
    pub fn hear(&mut self, input: &RawInput) -> bool {
        let moves = self.moves();
        self.input.hear(input, heed(&mut self.ui, input, moves));
        if moves == Moves::Never {
            self.input.rest();
        }
        let kept = self.parts.hooks.raw.as_mut().is_some_and(|raw| raw(&mut self.ui, input));
        if !kept {
            for event in events(input) {
                let key = if let Event::Key(key) = event { Some(key) } else { None };
                let taken = self.take(event);
                if let Some(steered) = key.filter(|_| !taken).and_then(steer) {
                    self.take(steered);
                }
            }
        }
        self.settle();
        kept
    }

    /// Has these be the connected controllers, as they now are: `App::pads` first, and the interface if that doesn't keep them.
    /// Returns whether they were kept. Leaning a stick moves no focus here, as it does in a window.
    pub fn pads(&mut self, pads: &[Pad]) -> bool {
        let moves = self.moves();
        self.input.hear_pads(pads, heed(&mut self.ui, &RawInput::Focus(true), moves));
        if moves == Moves::Never {
            self.input.rest();
        }
        let before = std::mem::replace(&mut self.told_pads, pads.to_vec());
        let kept = self.parts.hooks.pads.as_mut().is_some_and(|told| told(&mut self.ui, pads));
        let of = |id: usize| before.iter().find(|pad| pad.id == id);
        let pressed = pads.iter().flat_map(|pad| {
            pad.buttons.iter().filter(|button| !of(pad.id).is_some_and(|before| before.is_down(**button)))
        });
        let events = pressed.filter(|_| !kept).filter_map(|button| (self.window.pad_events)(*button));
        for event in events.collect::<Vec<_>>() {
            self.take(event);
        }
        self.settle();
        kept
    }

    fn take(&mut self, event: Event) -> bool {
        let response = self.ui.handle(event);
        response.messages.into_iter().for_each(|message| (self.parts.on_message)(&mut self.ui, message));
        response.consumed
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
        self.sort_asked();
        std::mem::take(&mut self.requests)
    }

    fn sort_asked(&mut self) {
        for asked in self.asked.try_iter() {
            match asked {
                Asked::Window(request) => self.requests.push(request),
                Asked::Call(called) => self.calls.push_back(called),
                Asked::Hears(name, hears) => drop(self.hears.insert(name, hears)),
                #[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
                Asked::Dialog(dialog) => self.dialogs.push_back(dialog),
            }
        }
    }

    /// The first of `Handle::call`'s that hasn't been answered. A test has no Swift or Kotlin to do it.
    pub fn called(&mut self) -> Option<&Called> {
        self.sort_asked();
        self.calls.front()
    }

    /// Answers the one that `called` gives. Panics if there's none.
    #[track_caller]
    pub fn answer(&mut self, answer: Answer) {
        self.sort_asked();
        let called = self.calls.pop_front().expect("nothing was called");
        (called.done)(answer);
        self.settle();
    }

    /// Says something as `Guipui.tell` would, to what was given to `Handle::on_told` with this name. Panics if nothing was.
    #[track_caller]
    pub fn tell(&mut self, name: &str, data: impl Into<Data>) {
        self.sort_asked();
        self.hears.get(name).unwrap_or_else(|| panic!("nothing hears {name:?}"))(data.into());
        self.settle();
    }

    /// The system's dialog that's open, if there is one. None is shown in a test.
    #[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
    pub fn dialog(&mut self) -> Option<&DialogAsked> {
        self.sort_asked();
        self.dialogs.front()
    }

    /// Answers the dialog that's open with these, or with nothing as when it's cancelled. One for saving does write to
    /// the place it's given. Panics if none is open.
    #[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
    #[track_caller]
    pub fn choose<Place: Into<PathBuf>>(&mut self, places: impl IntoIterator<Item = Place>) {
        self.sort_asked();
        let dialog = self.dialogs.pop_front().expect("no dialog is open");
        (dialog.done)(places.into_iter().map(Into::into).collect());
        self.settle();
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

    /// As when its window is hidden, covered or left, or comes back.
    pub fn showing(&mut self, showing: Showing) {
        self.unseen = !showing.seen;
        if let Some(told) = &mut self.parts.hooks.showing {
            told(&mut self.ui, showing);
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

/// What a window makes of it for the interface.
fn events(input: &RawInput) -> Vec<Event> {
    let kind = PointerKind::Mouse;
    match *input {
        RawInput::Pointer { position } => vec![Event::PointerMove { pointer: PointerId::MOUSE, position, kind }],
        RawInput::Button { button: RawButton::Left, down: true, position } => {
            vec![Event::PointerDown { pointer: PointerId::MOUSE, position, kind }]
        }
        RawInput::Button { button: RawButton::Left, down: false, position } => {
            vec![Event::PointerUp { pointer: PointerId::MOUSE, position }]
        }
        RawInput::Button { button, down, position } => {
            let button = match button {
                RawButton::Left => PointerButton::Main,
                RawButton::Right => PointerButton::Secondary,
                RawButton::Middle => PointerButton::Middle,
                RawButton::Back => PointerButton::Back,
                RawButton::Forward => PointerButton::Forward,
            };
            let opens = down && button == PointerButton::Secondary;
            let pressed = Event::Button { button, down, position, kind };
            std::iter::once(pressed).chain(opens.then_some(Event::Secondary { position })).collect()
        }
        RawInput::Wheel { delta, position } => vec![Event::Notch { position, delta }],
        RawInput::Key { key: RawKey::Known(key), down, repeat, ref text, .. } => {
            let changed = (!repeat).then_some(Event::KeyChange(KeyChange { key, down }));
            let does = match text {
                Some(text) => Event::Text(text.clone()),
                None => Event::Key(key),
            };
            changed.into_iter().chain(down.then_some(does)).collect()
        }
        RawInput::Touch { finger, phase, position } => {
            let (pointer, kind) = (PointerId(finger + 1), PointerKind::Touch);
            vec![match phase {
                RawTouch::Down => Event::PointerDown { pointer, position, kind },
                RawTouch::Move => Event::PointerMove { pointer, position, kind },
                RawTouch::Up => Event::PointerUp { pointer, position },
                RawTouch::Cancel => Event::PointerCancel { pointer },
            }]
        }
        RawInput::Focus(false) => vec![Event::LetGo],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::time::Duration;

    use guipui::element::{Element, column, text, viewport};
    use guipui::event::Key;
    #[cfg(feature = "dialogs")]
    use guipui::file::File;
    use guipui::geometry::Size;
    use guipui::paint::image::ImageId;
    use guipui::ui::Ui;

    use super::Bench;
    use crate::app::{App, Handle};
    #[cfg(feature = "dialogs")]
    use crate::dialog::{Dialog, Wants};
    use crate::held::{Input, Moves};
    use crate::link::Link;
    use crate::multi_window::Windows;
    use crate::pad::{Pad, PadButton};
    use crate::started::Started;
    use crate::{Buzz, Closing, RawButton, RawInput, RawKey, Request, Showing, Viewport, ViewportFrame, Window};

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

        fn showing(&mut self, showing: Showing, _ui: &mut Ui<Msg>) {
            self.did.push(if showing.seen { "seen" } else { "unseen" }.to_owned());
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
        bench.app().handle.request(Request::Buzz(Buzz::Tap));
        assert_eq!(bench.requests(), [Request::Buzz(Buzz::Tap)]);
        assert!(!bench.close(Closing::Window), "it has something to save");
        bench.wait_until(|notes| !notes.unsaved);
        bench.follow(&Link::new("page"));
        bench.start_again(&Started { arguments: Vec::new(), folder: PathBuf::from("there") });
        bench.showing(Showing { seen: false, focused: false });
        bench.showing(Showing::AT_FIRST);
        assert_eq!(bench.ui.visible_texts(), ["opened asked saved page there unseen seen"]);
        assert!(bench.close(Closing::Quit));
        assert_eq!(bench.app().did.last().map(String::as_str), Some("closed"));
    }

    #[test]
    fn an_application_is_told_of_each_size_it_is_reviewed_at() {
        let mut bench =
            Bench::new(Size::new(300.0, 300.0), |handle, _| Files { handle, wide: Vec::new(), chosen: None });
        let problems = bench.review_at([Size::new(500.0, 300.0), Size::new(40.0, 300.0)]);
        assert!(problems.iter().all(|problem| problem.size.width == 40.0), "{problems:?}");
        assert_eq!(bench.app().wide, [300.0, 500.0, 40.0, 300.0]);
    }

    struct Two;

    impl App for Two {
        type Message = ();

        fn view(&self) -> Element<()> {
            column()
        }

        fn update(&mut self, _message: (), _ui: &mut Ui<()>) {}

        fn windows(&mut self, windows: &mut Windows<()>) {
            if !windows.is_open("two") {
                windows.open("two", Window::default(), column().child(text("Words").key("words")));
            }
        }
    }

    #[test]
    fn words_have_a_width_in_every_window() {
        let mut bench = Bench::new(Size::new(300.0, 300.0), |_, _| Two);
        assert!(bench.windows().ui("two").expect("it's open").rect("words").width > 0.0);
    }

    /// Keeps how wide its page is, and what was chosen.
    struct Files {
        handle: Handle<Told>,
        wide: Vec<f32>,
        chosen: Option<String>,
    }

    #[derive(Clone)]
    enum Told {
        Wide(f32),
        Open,
        Chosen(Option<String>),
    }

    impl App for Files {
        type Message = Told;

        fn view(&self) -> Element<Told> {
            column()
                .fill()
                .on_layout(|rect| Told::Wide(rect.width))
                .child(text("Open").key("open").on_press(Told::Open))
        }

        fn update(&mut self, message: Told, _ui: &mut Ui<Told>) {
            match message {
                Told::Wide(wide) => self.wide.push(wide),
                Told::Chosen(chosen) => self.chosen = chosen,
                Told::Open => {
                    let handle = self.handle.clone();
                    #[cfg(feature = "dialogs")]
                    if let Some(waker) = self.handle.waker() {
                        let done = move |file: Option<File>| {
                            handle.send(Told::Chosen(file.map(|file| file.name().to_owned())))
                        };
                        Dialog::new().title("Which one?").open(waker, done);
                    }
                }
            }
        }
    }

    #[test]
    fn it_has_heard_of_its_first_layout() {
        let bench = Bench::new(Size::new(400.0, 200.0), |handle, _| Files { handle, wide: Vec::new(), chosen: None });
        assert_eq!(bench.app().wide, [400.0]);
    }

    #[cfg(feature = "dialogs")]
    #[test]
    fn a_dialog_is_answered_by_the_test() {
        let mut bench =
            Bench::new(Size::new(400.0, 200.0), |handle, _| Files { handle, wide: Vec::new(), chosen: None });
        assert!(bench.dialog().is_none());
        bench.act(|ui| ui.click_key("open"));
        let asked = bench.dialog().unwrap();
        assert_eq!((asked.wants, asked.title.as_deref()), (Wants::File, Some("Which one?")));
        bench.choose(["/somewhere/notes.txt"]);
        assert_eq!(bench.app().chosen.as_deref(), Some("notes.txt"));
        bench.act(|ui| ui.click_key("open"));
        bench.choose::<PathBuf>([]);
        assert_eq!(bench.app().chosen, None);
        assert!(bench.dialog().is_none());
    }

    /// Says how wide it is, and has a second window with a button.
    struct Pair {
        wide: Option<f32>,
        pressed: u32,
        open: bool,
    }

    #[derive(Clone)]
    enum Second {
        Pressed,
        Closed,
    }

    impl App for Pair {
        type Message = Second;

        fn view(&self) -> Element<Second> {
            column().child(text(if self.wide.is_some_and(|wide| wide < 300.0) { "narrow" } else { "wide" }))
        }

        fn update(&mut self, message: Second, _ui: &mut Ui<Second>) {
            match message {
                Second::Pressed => self.pressed += 1,
                Second::Closed => self.open = false,
            }
        }

        fn resized(&mut self, size: Size, _ui: &mut Ui<Second>) -> bool {
            self.wide = Some(size.width);
            true
        }

        fn windows(&mut self, windows: &mut Windows<Second>) {
            if self.open {
                let button = text(format!("{}", self.pressed)).key("press").on_press(Second::Pressed);
                windows.open("second", Window::default(), column().child(button));
                windows.on_close("second", Second::Closed);
            } else {
                windows.close("second");
            }
        }
    }

    fn pair(size: Size) -> Bench<Pair> {
        Bench::new(size, |_, _| Pair { wide: None, pressed: 0, open: true })
    }

    #[test]
    fn it_knows_its_size_before_anything_is_drawn() {
        let mut bench = pair(Size::new(200.0, 100.0));
        assert_eq!(bench.ui.visible_texts(), ["narrow"]);
        bench.ui.resize(Size::new(400.0, 100.0));
        bench.settle();
        assert_eq!(bench.ui.visible_texts(), ["wide"]);
    }

    #[test]
    fn its_other_windows_open_hear_and_close() {
        let mut bench = pair(Size::new(400.0, 200.0));
        bench.act_in("second", |ui| ui.click_key("press"));
        assert_eq!(bench.windows().ui("second").unwrap().visible_texts(), ["1"]);
        bench.close_window("second");
        assert!(!bench.windows().is_open("second"));
    }

    #[test]
    fn it_can_have_the_fonts_of_its_window() {
        let made = |_, window: &mut Window| {
            window.fonts = vec![include_bytes!("../../guipui/tests/fonts/ComicNeue-Bold.ttf").to_vec()];
            window.system_fonts = false;
            Pair { wide: None, pressed: 0, open: false }
        };
        let bench = Bench::with_fonts(Size::new(200.0, 100.0), made);
        assert!(bench.fonts().is_some());
    }

    const FIELD: ImageId = ImageId(7);

    /// Fills its viewport with red, for half a second.
    struct Red {
        handle: Handle<&'static str>,
        left: f32,
    }

    impl Viewport for Red {
        fn draw(&mut self, frame: &ViewportFrame) -> bool {
            self.left -= frame.seconds;
            if self.left <= 0.0 && frame.seconds > 0.0 {
                self.handle.send("over");
            }
            let mut encoder = frame.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: frame.target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::RED), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            frame.queue.submit([encoder.finish()]);
            self.left > 0.0
        }
    }

    struct Scene {
        handle: Handle<&'static str>,
        heard: Vec<&'static str>,
    }

    impl App for Scene {
        type Message = &'static str;

        fn view(&self) -> Element<&'static str> {
            column().fill().child(viewport(FIELD).size(100, 50))
        }

        fn update(&mut self, message: &'static str, _ui: &mut Ui<&'static str>) {
            self.heard.push(message);
        }

        fn viewports(&mut self) -> Vec<(ImageId, Box<dyn Viewport>)> {
            vec![(FIELD, Box::new(Red { handle: self.handle.clone(), left: 0.5 }))]
        }
    }

    #[test]
    fn its_viewports_are_drawn_where_there_is_a_gpu() {
        let mut bench = Bench::with_fonts(Size::new(100.0, 100.0), |handle, _| Scene { handle, heard: Vec::new() });
        assert_eq!(bench.picture(1.0).pixel(50, 25)[3], 0, "it's empty before anything has drawn");
        let Some(moving) = bench.draw(0.3) else { return };
        assert!(moving && bench.app().heard.is_empty());
        let picture = bench.picture(2.0);
        assert_eq!((picture.width, picture.height), (200, 200));
        assert_eq!(picture.pixel(100, 50), [255, 0, 0, 255]);
        assert_eq!(picture.pixel(100, 150)[3], 0);
        assert_eq!(bench.draw(0.3), Some(false));
        assert_eq!(bench.app().heard, ["over"], "a picture lets no time go by");
    }

    /// Moves while it's told to, and jumps as Space is pressed or a controller's button is.
    #[derive(Default)]
    struct Ball {
        rolls: bool,
        seconds: Vec<f32>,
        jumps: usize,
        views: Cell<usize>,
    }

    impl App for Ball {
        type Message = bool;

        fn view(&self) -> Element<bool> {
            self.views.set(self.views.get() + 1);
            column().child(text("Roll").key("roll").on_press(true)).child(text("Stop").key("stop").on_press(false))
        }

        fn update(&mut self, rolls: bool, _ui: &mut Ui<bool>) {
            self.rolls = rolls;
        }

        fn moves(&self) -> Moves {
            if self.rolls { Moves::Always } else { Moves::Never }
        }

        fn frame(&mut self, seconds: f32, _input: &mut Input, _ui: &mut Ui<bool>) -> bool {
            self.seconds.push(seconds);
            false
        }

        fn raw(&mut self, input: &RawInput, _ui: &mut Ui<bool>) -> bool {
            let jumps = matches!(input, RawInput::Key { place, down: true, .. } if place == "Space");
            self.jumps += usize::from(jumps);
            jumps
        }

        fn pads(&mut self, pads: &[Pad], _ui: &mut Ui<bool>) -> bool {
            self.jumps += pads.iter().filter(|pad| pad.is_down(PadButton::South)).count();
            self.rolls
        }
    }

    #[test]
    fn frames_are_told_of_only_while_it_moves_and_begin_without_a_jump() {
        let mut bench = Bench::new(Size::new(300.0, 200.0), |_, _| Ball::default());
        bench.run(1.0);
        assert!(bench.app().seconds.is_empty());
        bench.act(|ui| ui.click_key("roll"));
        let views = bench.app().views.get();
        bench.frame(0.1);
        bench.frame(0.05);
        assert_eq!(bench.app().seconds, [1.0 / 60.0, 0.05]);
        assert_eq!(bench.app().views.get(), views);
        bench.act(|ui| ui.click_key("stop"));
        bench.run(1.0);
        assert_eq!(bench.app().seconds.len(), 2);
        bench.act(|ui| ui.click_key("roll"));
        bench.run(0.5);
        assert_eq!(bench.app().seconds.len(), 32);
    }

    #[test]
    fn keys_and_controllers_are_heard_by_the_application_and_then_by_the_interface() {
        let mut bench = Bench::new(Size::new(300.0, 200.0), |_, _| Ball::default());
        let key = |key: Key, place: &str| RawInput::key(RawKey::Known(key), place, true);
        assert!(bench.hear(&key(Key::Space, "Space")));
        assert!(!bench.hear(&key(Key::Tab, "Tab")));
        assert!(!bench.hear(&key(Key::Enter, "Enter")));
        assert!(bench.app().rolls);
        let south = Pad { buttons: vec![PadButton::South], ..Pad::default() };
        assert!(bench.pads(&[south]));
        assert_eq!(bench.app().jumps, 2);

        let stop = bench.ui.layout().find("stop").unwrap().rect.center();
        for down in [true, false] {
            bench.hear(&RawInput::button(RawButton::Left, down, stop));
        }
        assert!(!bench.app().rolls);
    }
}
