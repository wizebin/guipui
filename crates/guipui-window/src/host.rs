use std::cell::RefCell;
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::io;
use std::rc::Rc;
#[cfg(target_arch = "wasm32")]
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use guipui::element::Element;
#[cfg(target_arch = "wasm32")]
use guipui::event::Shortcut;
use guipui::event::{Direction, Event, Key, KeyChange, Modifiers, PointerButton, PointerId, PointerKind, steer};
use guipui::file::File;
use guipui::geometry::Point;
#[cfg(any(target_os = "ios", target_os = "android"))]
use guipui::geometry::{Insets, Rect};
#[cfg(target_os = "android")]
use guipui::id::NodeId;
use guipui::platform::Preferences;
use guipui::profile::{self, Phase};
use guipui::text::fonts::Fonts;
#[cfg(not(target_arch = "wasm32"))]
use guipui_host::clipboard::leave_clipboard;
#[cfg(target_os = "linux")]
use guipui_host::clipboard::provide_clipboard;
use guipui_host::{Held, STICK_SCROLL, STICK_SLACK, leaning};
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
use web_time::Instant;
use winit::application::ApplicationHandler;
#[cfg(not(target_arch = "wasm32"))]
use winit::data_transfer::TypedData;
use winit::data_transfer::{DataTransferId, TypeHint};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, PointerKind as Pointed,
    TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, DndAction};
use winit::keyboard::{Key as WindowKey, NamedKey};
use winit::monitor::Fullscreen;
#[cfg(target_os = "linux")]
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
#[cfg(target_os = "linux")]
use winit::window::UserAttentionType;
#[cfg(target_os = "linux")]
use winit::window::Window as WinitWindow;
use winit::window::{CursorGrabMode, WindowId};

#[cfg(not(target_arch = "wasm32"))]
use crate::OnStarted;
#[cfg(target_os = "android")]
use crate::address::back;
use crate::buzz::buzz as buzz_it;
use crate::held::{Input, Moves, heed};
use crate::input::{
    By, held_key, moved_by, named_key, other_button, placed, pressed_by, raw_input, taken, unmodified, wheel,
};
use crate::link::Link;
#[cfg(target_os = "macos")]
use crate::mac_view::{Passed, Saying};
#[cfg(any(target_os = "macos", windows))]
use crate::menus::bar::Bar;
#[cfg(any(target_os = "macos", windows, feature = "tray"))]
use crate::menus::items::{Chosen, listen};
use crate::multi_window::Windows;
#[cfg(not(target_arch = "wasm32"))]
use crate::multi_window::displays;
use crate::pad::reader::Pads;
use crate::pad::{Lean, Moved, Pad, PadButton};
use crate::pane::{FRAME_PATIENCE, Open, Pane, level};
#[cfg(target_os = "android")]
use crate::phone::android as phone;
#[cfg(target_os = "ios")]
use crate::phone::ios as phone;
#[cfg(any(target_os = "ios", target_os = "android"))]
use crate::phone::views::{Said, Saying};
use crate::proxy::Proxy;
use crate::reader::Asked as AccessAsked;
#[cfg(not(target_arch = "wasm32"))]
use crate::screen::Screen;
use crate::screen::{Graphics, draw_next, pixels_of};
use crate::steps::after_rest;
#[cfg(not(target_arch = "wasm32"))]
use crate::system::carry::paths::path_of;
#[cfg(target_arch = "wasm32")]
use crate::system::carry::{Carried, TAKES};
use crate::system::carry_out::system::carry_out;
#[cfg(target_os = "macos")]
use crate::system::macos::Covers;
#[cfg(target_os = "macos")]
use crate::system::macos::floating::{self, Awake, Watch};
#[cfg(target_os = "macos")]
use crate::system::macos::screens::Changes;
use crate::system::pen::pen_pressure;
#[cfg(target_os = "linux")]
use crate::system::portal;
use crate::system::preferences::preferences;
#[cfg(target_os = "macos")]
use crate::system::reopen::Reopened;
#[cfg(target_os = "linux")]
use crate::system::wayland::Wayland;
#[cfg(feature = "tray")]
use crate::tray::system::{self, Shown as ShownTray};
#[cfg(feature = "tray")]
use crate::tray::{OnTray, Tray, TrayEvent};
#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
use crate::typed::Typed;
use crate::viewport::Shown;
use crate::visit::{show_file, visit};
#[cfg(target_arch = "wasm32")]
use crate::web::typing::{follow, typed};
#[cfg(target_arch = "wasm32")]
use crate::web::{name_page, page_showing};
use crate::{
    AskMoves, Between, CloseRequested, Closing, Dropped, EachFrame, Hooks, Incoming, OnFrame, OnLink, OnMessage,
    OnPads, OnPreferences, OnResized, OnShowing, OnWindows, Raw, RawInput, RawTouch, Request, RunError, Showing, Tick,
    Wake, Window,
};

const PROFILE: &str = "GUIPUI_PROFILE";
const PAD_POLL: Duration = Duration::from_millis(16);
const SOONEST: Duration = Duration::from_millis(1);
/// The system tells of no moves while something is dragged between applications.
#[cfg(target_os = "macos")]
const DRAG_POLL: Duration = Duration::from_millis(30);
/// How often to look for the pointer while it moves over a window that leaves the focus.
#[cfg(target_os = "macos")]
const GLANCE: Duration = Duration::from_millis(8);
/// The same once it has been still for `RESTING`.
#[cfg(target_os = "macos")]
const SLOW_GLANCE: Duration = Duration::from_millis(16);
#[cfg(target_os = "macos")]
const RESTING: Duration = Duration::from_millis(500);
const PAD_WATCH: Duration = Duration::from_millis(500);
const MAIN: usize = 0;
/// Apart from any that the system gives a finger of its own.
#[cfg(target_os = "ios")]
const FROM_VIEW: PointerId = PointerId(u64::MAX);
#[cfg(not(target_arch = "wasm32"))]
const MOST_MISSES: u32 = 20;
#[cfg(not(target_arch = "wasm32"))]
const MOST_LOSSES: u32 = 5;

/// Why it never opened, for who ran it, as the event loop keeps the host to itself.
pub type Failed = Rc<RefCell<Option<RunError>>>;

pub struct Host<M: Clone + 'static> {
    main: Pane<M>,
    /// The views that were asked to go back this time and had nothing to go back to.
    #[cfg(target_os = "android")]
    stayed: Vec<NodeId>,
    windows: Windows<M>,
    graphics: Option<Graphics>,
    #[cfg(target_os = "macos")]
    covers: Covers,
    #[cfg(any(target_os = "macos", windows))]
    bar: Option<Bar>,
    fonts: Fonts,
    on_message: OnMessage<M>,
    each_frame: Option<EachFrame<M>>,
    moves: Option<AskMoves>,
    on_frame: Option<OnFrame<M>>,
    /// The last frame was one of several.
    moved: bool,
    input: Input,
    idle: Option<Between<M>>,
    tick: Option<Tick>,
    ticked: Instant,
    incoming: Option<Incoming<M>>,
    on_windows: Option<OnWindows<M>>,
    proxy: Proxy,
    hears: Receiver<Wake>,
    close_requested: Option<CloseRequested<M>>,
    closing: Option<Between<M>>,
    finished: bool,
    dropped: Option<Dropped<M>>,
    #[cfg(feature = "tray")]
    on_tray: Option<OnTray<M>>,
    #[cfg(feature = "tray")]
    tray: Option<ShownTray>,
    #[cfg(feature = "tray")]
    pressing: bool,
    #[cfg(any(target_os = "macos", windows, feature = "tray"))]
    listening: bool,
    raw: Option<Raw<M>>,
    /// The pointer should be held whenever this is the window in front.
    holding: bool,
    grabbed: Option<CursorGrabMode>,
    on_pads: Option<OnPads<M>>,
    told_pads: Vec<Pad>,
    on_preferences: Option<OnPreferences<M>>,
    on_link: Option<OnLink<M>>,
    #[cfg(not(target_arch = "wasm32"))]
    on_started: Option<OnStarted<M>>,
    preferences: Option<Preferences>,
    on_showing: Option<OnShowing<M>>,
    on_resized: Option<OnResized<M>>,
    showing: Showing,
    /// Whether that may have changed.
    seeing: bool,
    #[cfg(target_os = "macos")]
    reopened: Option<Retained<Reopened>>,
    #[cfg(target_os = "macos")]
    watch: Option<Watch>,
    #[cfg(target_os = "macos")]
    awake: Awake,
    #[cfg(target_os = "macos")]
    screens: Option<Changes>,
    pads_kept: bool,
    /// Something on a controller is held that goes on doing what it does.
    pads_going: bool,
    #[cfg(any(target_os = "ios", target_os = "android"))]
    edges: (Insets, Vec<Rect>, f32),
    #[cfg(target_os = "linux")]
    wayland: Option<Wayland>,
    pads: Option<Pads>,
    held: Held,
    buttons: Vec<PadButton>,
    leans: HashMap<Lean, f32>,
    started: Instant,
    last_pads: Instant,
    failed: Failed,
    #[cfg(not(target_arch = "wasm32"))]
    losses: u32,
}

impl<M: Clone + 'static> Host<M> {
    pub fn new(
        settings: Window,
        root: Element<M>,
        fonts: Fonts,
        on_message: OnMessage<M>,
        hooks: Hooks<M>,
        (proxy, hears): (Proxy, Receiver<Wake>),
        failed: Failed,
    ) -> Host<M> {
        let pads = settings.controllers.then(Pads::open).flatten();
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let natives = phone::has_views();
        // They're behind what's drawn, which has to let them through.
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let settings = Window { transparent: settings.transparent || natives, ..settings };
        let mut main = Pane::new("", settings, root, &fonts);
        #[cfg(any(target_os = "ios", target_os = "android"))]
        main.ui.set_natives(natives);
        main.viewports = hooks.viewports.into_iter().map(|(id, viewport)| Shown::new(id, viewport)).collect();
        Host {
            main,
            windows: Windows::new(fonts.clone()),
            graphics: None,
            #[cfg(target_os = "macos")]
            covers: Covers::default(),
            #[cfg(target_os = "android")]
            stayed: Vec::new(),
            #[cfg(any(target_os = "macos", windows))]
            bar: None,
            fonts,
            on_message,
            each_frame: hooks.each_frame,
            moves: hooks.moves,
            on_frame: hooks.frame,
            moved: false,
            input: Input::default(),
            idle: hooks.idle,
            tick: hooks.tick,
            ticked: Instant::now(),
            incoming: hooks.incoming,
            on_windows: hooks.windows,
            proxy,
            hears,
            close_requested: hooks.close_requested,
            closing: hooks.closing,
            finished: false,
            dropped: hooks.dropped,
            #[cfg(feature = "tray")]
            on_tray: hooks.tray,
            #[cfg(feature = "tray")]
            tray: None,
            #[cfg(feature = "tray")]
            pressing: false,
            #[cfg(any(target_os = "macos", windows, feature = "tray"))]
            listening: false,
            raw: hooks.raw,
            holding: false,
            grabbed: None,
            on_pads: hooks.pads,
            told_pads: Vec::new(),
            on_preferences: hooks.preferences,
            on_link: hooks.link,
            #[cfg(not(target_arch = "wasm32"))]
            on_started: hooks.started_again,
            preferences: None,
            on_showing: hooks.showing,
            on_resized: hooks.resized,
            showing: Showing::AT_FIRST,
            seeing: true,
            #[cfg(target_os = "macos")]
            reopened: None,
            #[cfg(target_os = "macos")]
            watch: None,
            #[cfg(target_os = "macos")]
            awake: Awake::default(),
            #[cfg(target_os = "macos")]
            screens: None,
            pads_kept: false,
            pads_going: false,
            #[cfg(any(target_os = "ios", target_os = "android"))]
            edges: (Insets::ZERO, Vec::new(), 0.0),
            #[cfg(target_os = "linux")]
            wayland: None,
            pads,
            held: Held::default(),
            buttons: Vec::new(),
            leans: HashMap::new(),
            started: Instant::now(),
            last_pads: Instant::now(),
            failed,
            #[cfg(not(target_arch = "wasm32"))]
            losses: 0,
        }
    }

    fn pane(&mut self, at: usize) -> &mut Pane<M> {
        if at == MAIN { &mut self.main } else { &mut self.windows.panes[at - 1] }
    }

    fn find(&self, id: WindowId) -> Option<usize> {
        if self.main.is(id) {
            return Some(MAIN);
        }
        self.windows.panes.iter().position(|pane| pane.is(id)).map(|place| place + 1)
    }

    fn in_front(&self) -> bool {
        cfg!(target_arch = "wasm32") || self.main.focused || self.windows.panes.iter().any(|pane| pane.focused)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn showing(&self) -> Showing {
        let mut panes = std::iter::once(&self.main).chain(&self.windows.panes);
        Showing { seen: panes.any(|pane| !pane.covered && pane.is_out()), focused: self.in_front() }
    }

    #[cfg(target_arch = "wasm32")]
    fn showing(&self) -> Showing {
        page_showing()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn shows_main(&self) -> bool {
        !self.main.covered && self.main.is_out()
    }

    #[cfg(target_arch = "wasm32")]
    fn shows_main(&self) -> bool {
        page_showing().seen
    }

    fn tell_showing(&mut self) {
        if self.main.open.is_none() || !(std::mem::take(&mut self.seeing) || cfg!(target_arch = "wasm32")) {
            return;
        }
        let showing = self.showing();
        if showing != std::mem::replace(&mut self.showing, showing)
            && let Some(told) = &mut self.on_showing
        {
            told(&mut self.main.ui, showing);
            self.main.redraw();
        }
    }

    fn focused(&self) -> usize {
        self.windows.panes.iter().position(|pane| pane.focused).map_or(MAIN, |place| place + 1)
    }

    fn handle(&mut self, at: usize, event: Event) -> bool {
        let pane = self.pane(at);
        let response = pane.ui.handle(event);
        pane.redraw();
        if let Some(files) = pane.ui.take_carried_out()
            && let Some(open) = &pane.open
        {
            carry_out(&*open.window, files);
        }
        self.deliver(response.messages);
        response.consumed
    }

    fn deliver(&mut self, messages: Vec<M>) {
        if messages.is_empty() {
            return;
        }
        let _timing = profile::time(Phase::Event, "on_message");
        for message in messages {
            (self.on_message)(&mut self.main.ui, message);
        }
        self.main.redraw();
    }

    #[cfg(target_arch = "wasm32")]
    fn paste(&mut self) {
        let held = self.main.modifiers;
        let paste = Shortcut::main(Key::Character('v'));
        self.handle(MAIN, Event::Modifiers(paste.modifiers));
        self.handle(MAIN, Event::Key(paste.key));
        self.handle(MAIN, Event::Modifiers(held));
    }

    #[cfg(target_arch = "wasm32")]
    fn typed_in_page(&mut self) {
        if let Some(typed) = typed() {
            self.type_over(&typed);
        }
    }

    /// The keyboard on the screen changes a copy of the field, and says nothing of it.
    #[cfg(any(target_os = "ios", target_os = "android"))]
    fn typed_on_screen(&mut self) {
        if let Some((typed, entered)) = phone::typed() {
            self.type_over(&typed);
            if entered {
                self.key(MAIN, Key::Enter);
            }
        }
    }

    #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
    fn type_over(&mut self, typed: &Typed) {
        let Typed { start, end, with, anchor, caret } = typed;
        let response = self.main.ui.type_over(*start, *end, with, *anchor, *caret);
        self.main.redraw();
        self.deliver(response.messages);
    }

    fn touched(&mut self, at: usize, pointer: PointerId, phase: TouchPhase, position: Point) {
        self.handle(
            at,
            match phase {
                TouchPhase::Started => Event::PointerDown { pointer, position, kind: PointerKind::Touch },
                TouchPhase::Moved => Event::PointerMove { pointer, position, kind: PointerKind::Touch },
                TouchPhase::Ended => Event::PointerUp { pointer, position },
                TouchPhase::Cancelled => Event::PointerCancel { pointer },
            },
        );
    }

    fn finger(&mut self, at: usize, finger: u64, phase: TouchPhase, position: Point, pressure: Option<f32>) {
        let (pointer, pane) = (PointerId(finger + 1), self.pane(at));
        pane.cursorless = true;
        match phase {
            TouchPhase::Started => {
                pane.fingers.insert(finger);
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                pane.fingers.remove(&finger);
            }
            TouchPhase::Moved => {}
        }
        self.pressed_by(at, pointer, pressure);
        self.touched(at, pointer, phase, position);
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if phase == TouchPhase::Ended && self.main.ui.typing().is_some_and(|field| field.area.contains(position)) {
            phone::show_keyboard();
        }
        #[cfg(target_arch = "wasm32")]
        if phase == TouchPhase::Ended && self.pane(at).ui.typing().is_some_and(|field| field.area.contains(position)) {
            follow(self.pane(at).typing_in_page(), true);
        }
    }

    #[cfg(any(target_os = "ios", target_os = "android"))]
    fn view_says(&mut self, saying: Saying) {
        let Some(id) = self.main.views.id_of(saying.view) else { return };
        match saying.said {
            Said::Told(name, data) => {
                let response = self.main.ui.native_told(id, &name, &data);
                self.main.redraw();
                self.deliver(response.messages);
            }
            Said::Focused => {
                self.main.ui.native_focused(id);
                self.main.redraw();
            }
            #[cfg(target_os = "android")]
            Said::Back(false) => {
                self.stayed.push(id);
                self.go_back();
            }
            #[cfg(target_os = "android")]
            Said::Back(true) => self.stayed.clear(),
            #[cfg(target_os = "ios")]
            Said::Back(_) => {}
        }
    }

    /// Back closes what's open over the rest, then is for the views, then goes over the pages, and then leaves.
    #[cfg(target_os = "android")]
    fn go_back(&mut self) {
        if let Some(id) = self.main.ui.native_back(&self.stayed)
            && self.main.views.asks_back(id)
        {
            return;
        }
        self.stayed.clear();
        if self.handle(MAIN, Event::Back) {
            return;
        }
        match back() {
            Some(link) => self.follow_link(&link),
            None => phone::leave(),
        }
    }

    fn follow_link(&mut self, link: &Link) {
        if let Some(told) = &mut self.on_link {
            told(&mut self.main.ui, link);
            self.main.redraw();
        }
    }

    /// A phone says nothing of any of these, only wakes the application.
    #[cfg(any(target_os = "ios", target_os = "android"))]
    fn look_at_phone(&mut self) {
        let Some(open) = &self.main.open else { return };
        let window = &*open.window;
        let edges = (phone::safe_area(window), phone::covered(window), phone::keyboard(window));
        let dark = phone::is_dark(&*open.window);
        if self.edges != edges {
            self.edges = edges;
            self.main.redraw();
        }
        if self.preferences.is_some_and(|known| known.dark != dark) {
            self.see_preferences(MAIN);
        }
        #[cfg(target_os = "android")]
        if let Some(link) = phone::followed() {
            self.follow_link(&link);
        }
        self.typed_on_screen();
    }

    /// Whether anything would take them there.
    fn carried_to(&mut self, at: usize, position: Option<Point>) -> bool {
        self.pane(at).carrying = Some(position);
        self.handle(at, Event::FilesOver { position }) || self.dropped.is_some()
    }

    fn files_over(&mut self, event_loop: &dyn ActiveEventLoop, at: usize, id: DataTransferId, position: Option<Point>) {
        let taken = self.carried_to(at, position);
        // Their sender may only let them be moved, and what's done with them here is the same.
        let actions: &[DndAction] = if taken { &[DndAction::Copy, DndAction::Move] } else { &[] };
        event_loop.set_valid_dnd_actions(id, actions).ok();
    }

    /// Which files they are can take a while to be told.
    #[cfg(not(target_arch = "wasm32"))]
    fn files_told(&mut self, at: usize, told: &dyn TypedData) {
        let files = match told.try_as_uris() {
            Err(why) if why.kind() == io::ErrorKind::WouldBlock => return,
            told => {
                told.unwrap_or_default().iter().filter_map(|address| path_of(address)).map(File::at).collect::<Vec<_>>()
            }
        };
        self.pane(at).dropping = None;
        if files.is_empty() {
            self.carried_away(at);
        } else {
            self.drop_in(at, files);
        }
    }

    fn carried_away(&mut self, at: usize) {
        if self.pane(at).carrying.take().is_some() {
            self.handle(at, Event::FilesLeft);
        }
    }

    fn drop_in(&mut self, at: usize, files: Vec<File>) {
        let position = self.pane(at).carrying.take().flatten();
        let taken = self.handle(at, Event::FilesDropped { position, files: files.clone() });
        if let Some(dropped) = self.dropped.as_mut().filter(|_| !taken) {
            files.into_iter().for_each(|file| dropped(&mut self.main.ui, file));
            self.main.redraw();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn carry(&mut self, carried: Carried) {
        match carried {
            Carried::Over { position } => {
                let taken = self.carried_to(MAIN, Some(position));
                TAKES.store(taken, Ordering::Relaxed);
            }
            Carried::Left => self.carried_away(MAIN),
            Carried::Dropped(files) => self.drop_in(MAIN, files),
        }
    }

    #[cfg(target_os = "linux")]
    fn listen_on_wayland(&mut self, window: &dyn WinitWindow) {
        let Ok(RawDisplayHandle::Wayland(handle)) = window.display_handle().map(|handle| handle.as_raw()) else {
            return;
        };
        // It's dropped with the host, while the connection is still open.
        if let Some((wayland, clipboard)) = unsafe { Wayland::listen(handle.display.as_ptr()) } {
            provide_clipboard(Some(clipboard));
            self.wayland = Some(wayland);
        }
    }

    /// Closes what a press outside of it does, as one that leaves the focus has none to lose.
    #[cfg(target_os = "macos")]
    fn pressed_elsewhere(&mut self) {
        let (pointer, position) = (PointerId::MOUSE, Point::new(f32::MIN, f32::MIN));
        for at in 0..=self.windows.panes.len() {
            let pane = self.pane(at);
            if !pane.settings.takes_focus && pane.open.is_some() && pane.ui.is_open() {
                self.handle(at, Event::PointerDown { pointer, position, kind: PointerKind::Mouse });
                self.handle(at, Event::PointerUp { pointer, position });
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn mac_view_says(&mut self, saying: &Saying) {
        for at in 0..=self.windows.panes.len() {
            let pane = self.pane(at);
            if let Some(id) = pane.mac_views.said_by(saying) {
                let response = pane.ui.native_told(id, &saying.name, &saying.data);
                pane.redraw();
                return self.deliver(response.messages);
            }
        }
    }

    /// The system says nothing of a view that takes the focus, and winit isn't given the keys it has.
    #[cfg(target_os = "macos")]
    fn follow_mac_views(&mut self) {
        for at in 0..=self.windows.panes.len() {
            let pane = self.pane(at);
            let Some(window) = pane.open.as_ref().map(|open| open.window.clone()) else { continue };
            if let Some(Passed { from, forward }) = pane.mac_views.passed(&*window) {
                pane.ui.native_focused(from);
                let held = pane.modifiers;
                self.handle(at, Event::Modifiers(Modifiers { shift: !forward, ..Modifiers::NONE }));
                self.handle(at, Event::Key(Key::Tab));
                self.handle(at, Event::Modifiers(held));
            } else if let Some(id) = pane.mac_views.newly_focused(&*window) {
                pane.ui.native_focused(id);
                pane.redraw();
            }
        }
    }

    /// Has the pointer go to what's behind the windows that let it, wherever nothing in them wants it. The system asks a
    /// window as a whole, so this keeps up with the pointer and with what moves under it. Returns when to look again.
    #[cfg(target_os = "macos")]
    fn let_through(&mut self) -> Option<Duration> {
        let panes = || std::iter::once(&self.main).chain(&self.windows.panes);
        let watches = |pane: &Pane<M>| pane.settings.passes_through || !pane.settings.takes_focus;
        if !panes().any(|pane| watches(pane) && pane.open.is_some()) {
            self.watch = None;
            self.awake.set(false);
            return None;
        }
        floating::watch(
            panes().filter(|pane| watches(pane)).filter_map(|pane| pane.open.as_ref().map(|open| &*open.window)),
        );
        self.watch.get_or_insert_with(|| Watch::new(self.proxy.clone()));
        let pressing = floating::is_pressing();
        for at in 0..=self.windows.panes.len() {
            let pane = self.pane(at);
            let Some(window) = pane.open.as_ref().map(|open| open.window.clone()) else { continue };
            if !pane.settings.passes_through {
                continue;
            }
            let scale = pane.scale();
            let place = floating::pointer_in(&*window).map(|at| Point::new(at.x / scale, at.y / scale));
            pane.pressing &= pressing;
            let wanted = pane.pressing
                || place.is_some_and(|place| pane.ui.claims(place) || pressing && pane.ui.takes_files(place));
            if pane.let_through != wanted {
                continue;
            }
            pane.let_through = !wanted;
            window.set_cursor_hittest(wanted).ok();
            if !wanted {
                self.handle(at, Event::PointerLeave);
            } else if let Some(position) = place.filter(|_| !pressing) {
                pane.pointer = position;
                self.handle(at, Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
            }
        }
        let follows = self.follow_pointer(pressing);
        let drags = (pressing && floating::is_near()).then_some(DRAG_POLL);
        follows.into_iter().chain(drags).min()
    }

    /// Looks where the pointer is over the windows that leave the focus. With another application in front, the system tells
    /// them of only some of its moves. While a button is down it tells of all of them.
    #[cfg(target_os = "macos")]
    fn follow_pointer(&mut self, pressing: bool) -> Option<Duration> {
        let now = Instant::now();
        let looks = !pressing && !floating::is_in_front();
        let mut next: Option<Duration> = None;
        for at in 0..=self.windows.panes.len() {
            let pane = self.pane(at);
            let before = pane.followed;
            let window = pane.open.as_ref().map(|open| open.window.clone());
            let Some(window) = window.filter(|_| looks && !pane.settings.takes_focus && !pane.let_through) else {
                pane.followed = None;
                continue;
            };
            let scale = pane.scale();
            let place = floating::pointer_in(&*window).filter(|_| floating::is_topmost(&*window));
            let Some(position) = place.map(|at| Point::new(at.x / scale, at.y / scale)) else {
                pane.followed = None;
                if before.is_some() {
                    self.handle(at, Event::PointerLeave);
                }
                continue;
            };
            // What the system tells of is rounded, so it can be a little beside this.
            let apart = (position.x - pane.pointer.x).abs().max((position.y - pane.pointer.y).abs());
            let moved = before.filter(|_| apart < 1.0);
            let since = *pane.followed.insert(moved.unwrap_or(now));
            if moved.is_none() {
                (pane.pointer, pane.cursorless) = (position, false);
                self.handle(at, Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
            }
            let wait = if now.duration_since(since) < RESTING { GLANCE } else { SLOW_GLANCE };
            next = Some(next.map_or(wait, |next| next.min(wait)));
        }
        self.awake.set(next.is_some());
        next
    }

    /// Opens the main window, or on Android draws again on what's given back after being left.
    fn begin(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.main.open.is_some() {
            #[cfg(target_os = "android")]
            {
                self.main.draw_again_on(&mut self.graphics);
                self.main.covered = false;
                self.seeing = true;
            }
            return;
        }
        #[cfg(target_os = "linux")]
        portal::listen(self.proxy.clone());
        self.open(event_loop, MAIN);
        #[cfg(target_os = "ios")]
        if let Some(open) = &self.main.open {
            phone::opened(&open.window);
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.main.set_background(self.main.settings.background);
        if std::env::var_os(PROFILE).is_some() {
            profile::start();
        }
        #[cfg(target_os = "linux")]
        if let Some(window) = self.main.open.as_ref().map(|open| open.window.clone()) {
            self.listen_on_wayland(&*window);
        }
        #[cfg(any(target_os = "macos", windows))]
        if !self.main.settings.menus.is_empty() || cfg!(target_os = "macos") {
            self.hear_menus();
            let menus = std::mem::take(&mut self.main.settings.menus);
            self.bar =
                self.main.open.as_ref().map(|open| Bar::show(&menus, &self.main.settings.menu_words, &*open.window));
        }
        self.started = Instant::now();
        #[cfg(target_os = "macos")]
        {
            self.reopened = Reopened::hear(self.proxy.clone());
            self.screens = Some(Changes::hear(self.proxy.clone()));
        }
        #[cfg(feature = "tray")]
        {
            let look = self.main.settings.tray.take();
            self.set_tray(look);
        }
    }

    fn close(&mut self, event_loop: &dyn ActiveEventLoop, why: Closing) {
        if self.may_close(why) {
            event_loop.exit();
        }
    }

    pub fn may_close(&mut self, why: Closing) -> bool {
        let closes = self.close_requested.as_mut().is_none_or(|asked| asked(&mut self.main.ui, why));
        if !closes {
            self.main.redraw();
        }
        closes
    }

    /// What has to be done before the process ends, once.
    pub fn finish(&mut self) {
        if std::mem::replace(&mut self.finished, true) {
            return;
        }
        if let Some(mut closing) = self.closing.take() {
            closing(&mut self.main.ui);
        }
        // `GUIPUI_PROFILE=<file>` saves where the time of the last few seconds went.
        if let Some((path, report)) = std::env::var_os(PROFILE).zip(profile::report()) {
            std::fs::write(path, report.text()).ok();
        }
        #[cfg(not(target_arch = "wasm32"))]
        leave_clipboard();
    }

    fn close_asked(&mut self, event_loop: &dyn ActiveEventLoop, at: usize) {
        if at == MAIN {
            return self.close(event_loop, Closing::Window);
        }
        match self.pane(at).on_close.clone() {
            Some(message) => self.deliver(vec![message]),
            None => {
                let pane = self.windows.panes.remove(at - 1);
                self.put_away(pane);
            }
        }
    }

    #[cfg_attr(not(target_os = "macos"), expect(clippy::unused_self))]
    fn put_away(&mut self, pane: Pane<M>) {
        let Some(open) = &pane.open else { return };
        open.window.set_visible(false);
        #[cfg(target_os = "macos")]
        self.covers.cover(&*open.window, false);
    }

    #[cfg(target_arch = "wasm32")]
    #[expect(clippy::unused_self)]
    fn arrange(&mut self, _event_loop: &dyn ActiveEventLoop) {}

    #[cfg(not(target_arch = "wasm32"))]
    fn arrange(&mut self, event_loop: &dyn ActiveEventLoop) {
        let Some(on_windows) = &mut self.on_windows else { return };
        self.windows.displays = displays(event_loop);
        on_windows(&mut self.windows);
        for pane in std::mem::take(&mut self.windows.closed) {
            self.put_away(pane);
        }
        for at in 1..=self.windows.panes.len() {
            if self.pane(at).open.is_none() && !self.pane(at).refused {
                self.open(event_loop, at);
            }
            for request in std::mem::take(&mut self.pane(at).asked) {
                self.change(at, request);
            }
        }
    }

    fn open(&mut self, event_loop: &dyn ActiveEventLoop, at: usize) {
        let pane = if at == MAIN { &mut self.main } else { &mut self.windows.panes[at - 1] };
        let window = match pane.show(event_loop, &self.proxy, &mut self.graphics) {
            Ok(window) => window,
            Err(why) if at == MAIN => {
                self.failed.replace(Some(RunError::CannotStart(why)));
                return event_loop.exit();
            }
            Err(why) => {
                pane.refused = true;
                return log::error!("the window {:?} can't be opened: {why}", pane.name);
            }
        };
        if pane.settings.cover {
            #[cfg(target_os = "macos")]
            self.covers.cover(&*window, true);
            pane.settings.reveal(&*window, pane.settings.visible);
        }
        draw_next(&*window);
        self.see_preferences(at);
    }

    fn see_preferences(&mut self, at: usize) {
        let Some(open) = &self.pane(at).open else { return };
        let now = preferences(&*open.window);
        for pane in std::iter::once(&mut self.main).chain(&mut self.windows.panes) {
            if pane.ui.preferences() != now {
                pane.ui.set_preferences(now);
                pane.redraw();
            }
        }
        if self.preferences.replace(now) != Some(now) {
            let told = self.on_preferences.as_mut().and_then(|told| told(&now));
            self.deliver(told.into_iter().collect());
        }
    }

    #[cfg(any(target_os = "macos", windows, feature = "tray"))]
    fn chosen(&mut self, event_loop: &dyn ActiveEventLoop, chosen: Chosen) {
        let name = match chosen {
            Chosen::Quit => return self.close(event_loop, Closing::Quit),
            Chosen::Apart(name) => {
                let response = self.main.ui.choose_command_apart(&name);
                self.deliver(response.messages);
                #[cfg(feature = "tray")]
                if let Some(tray) = &mut self.tray {
                    tray.items.forget(&name);
                }
                return self.main.redraw();
            }
            Chosen::Command(name) => name,
        };
        // The menus are the main window's, and copying and the like are still for a field in the one being used.
        let shortcut =
            self.main.ui.commands().into_iter().find(|info| *info.name == *name).and_then(|info| info.shortcut);
        let at = self.focused();
        let field = at != MAIN && self.pane(at).ui.text_input_area().is_some();
        let taken = shortcut.filter(|_| field).map(|shortcut| {
            let pane = self.pane(at);
            pane.redraw();
            pane.ui.press_shortcut(&shortcut)
        });
        let response = match taken.filter(|response| response.consumed) {
            Some(response) => response,
            None => self.main.ui.choose_command(&name),
        };
        self.deliver(response.messages);
        #[cfg(any(target_os = "macos", windows))]
        if let Some(bar) = &mut self.bar {
            bar.items.forget(&name);
        }
        self.main.redraw();
    }

    #[cfg(any(target_os = "macos", windows, feature = "tray"))]
    fn hear_menus(&mut self) {
        if std::mem::replace(&mut self.listening, true) {
            return;
        }
        let proxy = self.proxy.clone();
        listen(move |chosen| {
            proxy.send(Wake::Chosen(chosen)).ok();
        });
    }

    #[cfg(feature = "tray")]
    fn set_tray(&mut self, look: Option<Tray>) {
        let Some(look) = look else {
            self.tray = None;
            return;
        };
        if let Some(tray) = &mut self.tray {
            return tray.change(look, &mut self.main.ui);
        }
        self.hear_menus();
        let proxy = self.proxy.clone();
        system::listen(move |place| {
            proxy.send(Wake::TrayPressed(place)).ok();
        });
        match ShownTray::show(look, &mut self.main.ui) {
            Ok(tray) => self.tray = Some(tray),
            Err(why) => self.tell_tray(TrayEvent::Refused(why)),
        }
    }

    #[cfg(feature = "tray")]
    fn tell_tray(&mut self, event: TrayEvent) {
        if let Some(on_tray) = &mut self.on_tray {
            on_tray(&mut self.main.ui, event);
        }
        self.main.redraw();
    }

    fn asked(&mut self, id: WindowId, asked: AccessAsked) {
        let Some(at) = self.find(id) else { return };
        let pane = self.pane(at);
        let Some(Open { window, access: Some(access), .. }) = &mut pane.open else { return };
        match asked {
            AccessAsked::Tree => {
                access.listening = true;
                access.bridge.forget();
                pane.announce();
                #[cfg(target_os = "android")]
                phone::show_reader_box();
            }
            AccessAsked::Stopped => access.listening = false,
            AccessAsked::Action(request) => {
                let Some((id, action)) = access.bridge.requested(&request) else { return };
                draw_next(&**window);
                if let Ok(response) = pane.ui.perform(id, &action) {
                    self.deliver(response.messages);
                }
            }
        }
    }

    fn key(&mut self, at: usize, key: Key) {
        if self.handle(at, Event::Key(key)) {
            return;
        }
        let shift = self.pane(at).modifiers.shift;
        let inspects = key == Key::Function(12) && self.pane(at).settings.inspector;
        if inspects && shift {
            let ui = &mut self.pane(at).ui;
            ui.set_profiling(!ui.profiling());
        } else if inspects {
            let ui = &mut self.pane(at).ui;
            let inspecting = ui.inspecting();
            ui.set_inspect(!inspecting);
        } else if let Some(steered) = steer(key) {
            self.handle(at, steered);
        }
    }

    /// Tries the key as it's marked, then as the sign it makes: Shift and `]` make `}`, and either may be bound.
    fn chord(&mut self, at: usize, event: &KeyEvent, held: bool) -> bool {
        let letter = |key: &WindowKey| match key {
            WindowKey::Character(typed) => typed.chars().flat_map(char::to_lowercase).next(),
            _ => None,
        };
        if !held {
            return false;
        }
        if letter(&event.logical_key) == Some(' ') {
            return self.handle(at, Event::Key(Key::Space));
        }
        let marked = letter(&unmodified(event));
        let made = letter(&event.logical_key).filter(|made| marked != Some(*made));
        // On a Russian or Greek keyboard, say, the key marked with C is still the one that copies.
        let foreign = marked.is_some_and(|marked| !marked.is_ascii());
        let place = foreign.then(|| placed(event.physical_key)).flatten();
        marked.into_iter().chain(made).chain(place).any(|letter| self.handle(at, Event::Key(Key::Character(letter))))
    }

    fn pressed_by(&mut self, at: usize, pointer: PointerId, pressure: Option<f32>) {
        if let Some(pressure) = pressure {
            self.handle(at, Event::Pressure { pointer, pressure });
        }
    }

    fn key_changed(&mut self, at: usize, event: &KeyEvent) {
        if let Some(key) = held_key(event).filter(|_| !event.repeat) {
            self.handle(at, Event::KeyChange(KeyChange { key, down: event.state == ElementState::Pressed }));
        }
    }

    fn typed(&mut self, at: usize, event: KeyEvent) {
        self.key_changed(at, &event);
        let pane = self.pane(at);
        let (modifiers, typing) = (pane.modifiers, pane.ui.text_input_area().is_some());
        // With Control or Command held, a letter is a shortcut. With Alt it may be, or may type a sign.
        let chord = modifiers.control || modifiers.meta;
        let free = modifiers.alt && !typing;
        if let Some(named) = named_key(&event.logical_key) {
            self.key(at, named);
        } else if event.logical_key == WindowKey::Named(NamedKey::ContextMenu) {
            self.handle(at, Event::Menu);
        } else if cfg!(target_os = "android") && event.logical_key == WindowKey::Named(NamedKey::BrowserBack) {
            #[cfg(target_os = "android")]
            self.go_back();
        } else if self.chord(at, &event, chord || free) || chord {
            // A shortcut nothing took mustn't be typed.
        } else if let Some(text) = event.text.filter(|text| !text.chars().any(char::is_control)) {
            // Holding Space down presses a button once.
            if !event.repeat || text != " " || typing {
                self.handle(at, Event::Text(text.to_string()));
            }
        }
    }

    /// An untouched stick can claim to be held hard over.
    fn without_untouched(&self, pad: Pad) -> Pad {
        let touched = |leans: [Lean; 2]| leans.iter().any(|lean| self.leans.contains_key(lean));
        let left = if touched([Lean::LeftAcross, Lean::LeftUp]) { pad.left } else { Point::ZERO };
        let right = if touched([Lean::RightAcross, Lean::RightUp]) { pad.right } else { Point::ZERO };
        Pad { left, right, ..pad }
    }

    fn tell_pads(&mut self) {
        // One that's used for something in front of this isn't for this.
        let now = self
            .pads
            .as_ref()
            .map(|pads| if cfg!(target_arch = "wasm32") || self.main.focused { pads.connected() } else { Vec::new() });
        let now = now.map(|pads| pads.into_iter().map(|pad| self.without_untouched(pad)).collect::<Vec<Pad>>());
        if let Some(now) = now.filter(|now| now != self.input.connected()) {
            let moves = self.moves();
            let heeds = heed(&mut self.main.ui, &RawInput::Focus(true), moves);
            self.input.hear_pads(&now, heeds);
            if moves == Moves::Never {
                self.input.rest();
            }
        }
        if let Some((on_pads, pads)) = self.on_pads.as_mut().zip(self.pads.as_ref()) {
            let now = pads.connected();
            if now != self.told_pads {
                self.pads_kept = on_pads(&mut self.main.ui, &now);
                self.told_pads = now;
            }
        }
    }

    fn read_pads(&mut self, seconds: f32) {
        // An untouched axis can claim to be held hard over, so only changes are followed.
        let mut pressed = Vec::new();
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if !self.in_front()
            && let Some(pads) = &mut self.pads
        {
            pads.let_go();
        }
        while let Some(moved) = self.pads.as_mut().and_then(Pads::moved) {
            if matches!(moved, Moved::Down(_) | Moved::Up(_)) {
                // One pressed and let go of within a frame is told of both times.
                self.tell_pads();
            }
            match moved {
                Moved::Down(button) => {
                    self.buttons.push(button);
                    pressed.push(button);
                }
                Moved::Up(button) => self.buttons.retain(|held| *held != button),
                Moved::Leant(lean, value) => {
                    self.leans.insert(lean, value);
                }
                Moved::Gone => {
                    self.buttons.clear();
                    self.leans.clear();
                }
            }
        }
        self.tell_pads();
        self.pads_going = false;
        if self.pads_kept {
            self.held = Held::default();
            return;
        }
        // A controller is heard whichever application is in front, and may be playing a game there. A browser only tells
        // the page in view.
        if !self.in_front() {
            self.held = Held::default();
            return;
        }
        let at = self.focused();
        for button in pressed {
            let Some(event) = (self.main.settings.pad_events)(button) else { continue };
            if let Event::Nav(direction) = &event {
                self.held.press(*direction);
                self.pane(at).cursorless = true;
            }
            #[cfg(target_os = "android")]
            if matches!(event, Event::Back) {
                self.go_back();
                continue;
            }
            let taken = self.handle(at, event.clone());
            if log::log_enabled!(log::Level::Debug) {
                let focused = self.pane(at).ui.focused();
                let named = self
                    .pane(at)
                    .ui
                    .access_tree()
                    .into_iter()
                    .find(|node| Some(node.id) == focused)
                    .map(|node| node.name);
                log::debug!("pad: {event:?} taken={taken} focus={named:?}");
            }
        }
        let lean = |lean: Lean| self.leans.get(&lean).copied().unwrap_or(0.0);
        let down = |button: PadButton| self.buttons.contains(&button);
        let on_pad = [
            (PadButton::Up, Direction::Up),
            (PadButton::Down, Direction::Down),
            (PadButton::Left, Direction::Left),
            (PadButton::Right, Direction::Right),
        ];
        let pad = on_pad.into_iter().find(|(button, _)| down(*button)).map(|(_, direction)| direction);
        let leant = pad.or_else(|| leaning(lean(Lean::LeftAcross), lean(Lean::LeftUp)));
        let scroll = Point::new(lean(Lean::RightAcross), -lean(Lean::RightUp));
        self.pads_going = leant.is_some() || scroll.length() > STICK_SLACK;
        if leant.is_some() {
            self.pane(at).cursorless = true;
        }
        if let Some(direction) = self.held.step(leant, seconds, pad.is_some()) {
            self.handle(at, Event::Nav(direction));
        }
        let for_game = at == MAIN && self.moves() != Moves::Never && !self.main.ui.takes_keys();
        if scroll.length() > STICK_SLACK && !for_game {
            self.pane(at)
                .ui
                .scroll_focused_by(Point::new(scroll.x * STICK_SCROLL * seconds, scroll.y * STICK_SCROLL * seconds));
        }
    }

    fn frame(&mut self, event_loop: &dyn ActiveEventLoop, at: usize) {
        #[cfg(target_arch = "wasm32")]
        self.typed_in_page();
        let now = Instant::now();
        let pane = self.pane(at);
        pane.asked_at = None;
        let seconds = pane.catch_up(now);
        if at == MAIN
            && let Some(each_frame) = &mut self.each_frame
            && each_frame(&mut self.main.ui, now.duration_since(self.started).as_secs_f32(), seconds)
        {
            event_loop.exit();
            return;
        }
        if at == MAIN
            && let Some(size) = self.main.fit()
            && let Some(resized) = &mut self.on_resized
        {
            resized(&mut self.main.ui, size);
        }
        if at == MAIN {
            let moves = self.goes_on();
            let rested = !std::mem::replace(&mut self.moved, moves);
            if moves && let Some(on_frame) = &mut self.on_frame {
                self.input.ready(&mut self.main.ui);
                on_frame(&mut self.main.ui, after_rest(seconds, rested), &mut self.input);
                self.input.framed();
                self.moved = self.goes_on();
            }
        }
        let messages = self.pane(at).ui.tick(seconds);
        self.deliver(messages);
        let always = at == MAIN && self.each_frame.is_some();
        let pane = if at == MAIN { &mut self.main } else { &mut self.windows.panes[at - 1] };
        pane.draw(&self.fonts, now, seconds, always);
        #[cfg(not(target_arch = "wasm32"))]
        self.recover(at);
    }

    fn moves(&mut self) -> Moves {
        let moves = self.moves.as_mut().map_or(Moves::Never, |moves| moves());
        // Asked last, as X11 is slow to say.
        if moves == Moves::Never || !self.shows_main() { Moves::Never } else { moves }
    }

    fn goes_on(&mut self) -> bool {
        let moves = self.moves();
        self.input.goes_on(moves)
    }

    /// Wayland gives a window that's out of sight no frames, and what's timed in it still has to happen.
    fn keep_time(&mut self, at: usize, now: Instant) {
        let pane = self.pane(at);
        let late = pane.asked_at.is_some_and(|asked| now.duration_since(asked) >= FRAME_PATIENCE);
        if !late || pane.due_in(now).is_none_or(|due| !due.is_zero()) {
            return;
        }
        let seconds = pane.catch_up(now);
        let messages = pane.ui.tick(seconds);
        // What `update` shows for them has to be there first, for a handler that asked for the focus to go to it.
        if messages.is_empty() {
            pane.ui.display_list();
        }
        self.deliver(messages);
    }

    /// The GPU goes away when its driver is updated or crashes, or it's unplugged.
    #[cfg(not(target_arch = "wasm32"))]
    fn recover(&mut self, at: usize) {
        let missing = self.pane(at).misses > MOST_MISSES;
        let Some(graphics) = self.graphics.as_ref().filter(|graphics| missing || graphics.is_lost()) else { return };
        graphics.give_up();
        self.losses += 1;
        for pane in std::iter::once(&mut self.main).chain(&mut self.windows.panes) {
            pane.let_go_of_gpu();
            pane.settings.software |= self.losses > MOST_LOSSES;
        }
        self.graphics = None;
        for pane in std::iter::once(&mut self.main).chain(&mut self.windows.panes) {
            pane.draw_again_on(&mut self.graphics);
        }
    }

    fn change(&mut self, at: usize, request: Request) {
        let pane = if at == MAIN { &self.main } else { &self.windows.panes[at - 1] };
        let Some(open) = &pane.open else { return };
        let window = &open.window.clone();
        self.seeing = true;
        match request {
            Request::Title(title) => {
                // winit only has it say what the canvas is.
                #[cfg(target_arch = "wasm32")]
                name_page(&title);
                window.set_title(&title);
            }
            Request::Visible(visible) => pane.settings.reveal(&**window, visible),
            #[cfg(target_os = "macos")]
            Request::Focus if !pane.settings.takes_focus => floating::take_keyboard(&**window),
            Request::Focus => {
                window.set_minimized(false);
                window.focus_window();
                // Wayland lets no window take the focus, only ask for it.
                #[cfg(target_os = "linux")]
                if !window.has_focus()
                    && matches!(window.window_handle().map(|handle| handle.as_raw()), Ok(RawWindowHandle::Wayland(_)))
                {
                    window.request_user_attention(Some(UserAttentionType::Informational));
                }
            }
            Request::Minimize => window.set_minimized(true),
            Request::Maximize(maximized) => window.set_maximized(maximized),
            Request::Move(corner) => window.set_outer_position(LogicalPosition::new(corner.x, corner.y).into()),
            Request::Resize(size) => {
                let _ = window.request_surface_size(LogicalSize::new(size.width, size.height).into());
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Request::Fullscreen(full) => phone::fill_screen(&**window, full),
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            // A page that's asked to leave what it isn't in says it's an error.
            Request::Fullscreen(false) if window.fullscreen().is_none() => {}
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            Request::Fullscreen(full) => window.set_fullscreen(full.then_some(Fullscreen::Borderless(None))),
            #[cfg(target_os = "macos")]
            Request::Cover(cover) => {
                self.covers.cover(&**window, cover);
            }
            #[cfg(not(target_os = "macos"))]
            Request::Cover(cover) => window.set_fullscreen(cover.then_some(Fullscreen::Borderless(None))),
            // What it is says how high it is.
            Request::OnTop(_) if !pane.settings.takes_focus && cfg!(target_os = "macos") => {}
            Request::OnTop(on_top) => window.set_window_level(level(on_top)),
            Request::ClickThrough(through) => {
                window.set_cursor_hittest(!through).ok();
            }
            Request::Background(background) => self.pane(at).set_background(background),
            Request::Clock(clock) => self.pane(at).set_clock(clock),
            Request::Frames(frames) => self.pane(at).settings.frames = frames,
            Request::Zoom(zoom) => self.pane(at).settings.zoom = zoom,
            Request::HoldPointer(hold) => {
                self.holding = hold;
                self.hold_pointer();
                return;
            }
            Request::Buzz(buzz) => {
                buzz_it(buzz);
                // There's nothing new to see.
                return;
            }
            Request::Drag => {
                window.drag_window().ok();
            }
            Request::Visit(address) => visit(&address),
            Request::ShowFile(path) => show_file(&path),
            Request::SavePicture(path) => self.pane(at).shot = Some(path),
            Request::Menus(_) | Request::Close => {}
            #[cfg(feature = "tray")]
            Request::Tray(_) | Request::PressTray => {}
        }
        draw_next(&**window);
    }
}

impl<M: Clone + 'static> Host<M> {
    fn hold_pointer(&mut self) {
        let Some(open) = &self.main.open else { return };
        let in_page = cfg!(target_arch = "wasm32");
        let wanted = self.holding && (self.main.focused || in_page);
        if wanted == self.grabbed.is_some() {
            return;
        }
        let grab = |mode| open.window.set_cursor_grab(mode).is_ok();
        let ways = [CursorGrabMode::Locked, CursorGrabMode::Confined];
        let held = ways.into_iter().find(|mode| wanted && grab(*mode));
        if held.is_none() {
            grab(CursorGrabMode::None);
        }
        // A page is told once the browser has agreed to it, and is shown no pointer then.
        if !in_page {
            open.window.set_cursor_visible(held.is_none());
            self.tell_held(held);
        }
    }

    fn tell_held(&mut self, held: Option<CursorGrabMode>) {
        let was = std::mem::replace(&mut self.grabbed, held);
        if was.is_some() != held.is_some()
            && let Some(raw) = &mut self.raw
        {
            raw(&mut self.main.ui, &RawInput::Held(held.is_some()));
        }
    }
}

impl<M: Clone + 'static> Host<M> {
    fn told(&mut self, event_loop: &dyn ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Access(event) => self.asked(event.window, event.asked),
            Wake::Look => {}
            #[cfg(target_os = "macos")]
            Wake::PressedElsewhere => self.pressed_elsewhere(),
            #[cfg(target_os = "macos")]
            Wake::MacView(saying) => self.mac_view_says(&saying),
            #[cfg(target_os = "macos")]
            Wake::AskMacView(key, call) => {
                let mut panes = std::iter::once(&mut self.main).chain(&mut self.windows.panes);
                // One that no view has answers by itself as it's let go of.
                panes.try_fold(call, |call, pane| pane.mac_views.ask(&key, call));
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Wake::View(saying) => self.view_says(saying),
            #[cfg(target_os = "ios")]
            Wake::Finger(phase, Point { x, y }) => {
                let larger = self.main.enlarged();
                let position = Point::new(x / larger, y / larger);
                self.touched(MAIN, FROM_VIEW, phase, position);
            }
            #[cfg(target_os = "ios")]
            Wake::Slid(by) => {
                let response = self.main.ui.slide_caret(by);
                self.main.redraw();
                self.deliver(response.messages);
            }
            #[cfg(target_arch = "wasm32")]
            Wake::Pasted => self.paste(),
            #[cfg(any(target_arch = "wasm32", target_os = "linux"))]
            Wake::Preferences => self.see_preferences(MAIN),
            #[cfg(target_arch = "wasm32")]
            Wake::LetGo => {
                self.handle(MAIN, Event::LetGo);
            }
            #[cfg(target_arch = "wasm32")]
            Wake::PointerHeld(held) => {
                self.holding &= held;
                self.tell_held(held.then_some(CursorGrabMode::Locked));
            }
            #[cfg(target_arch = "wasm32")]
            Wake::Announce => {
                if let Some(Open { access: Some(access), .. }) = &mut self.main.open {
                    access.adapter.due();
                }
                self.main.announce();
            }
            #[cfg(target_arch = "wasm32")]
            Wake::Resized => {
                self.main.keep_typing_in_view = true;
                self.main.redraw();
            }
            #[cfg(target_arch = "wasm32")]
            Wake::Typed => self.typed_in_page(),
            #[cfg(target_arch = "wasm32")]
            Wake::Composing(letters) => drop(self.handle(MAIN, Event::Compose(letters))),
            #[cfg(feature = "tray")]
            Wake::TrayPressed(place) => {
                if self.tray.as_ref().is_some_and(|tray| tray.hears()) {
                    self.tell_tray(TrayEvent::Pressed(place));
                }
            }
            #[cfg(feature = "tray")]
            Wake::Do(Request::Tray(look)) => self.set_tray(look),
            #[cfg(feature = "tray")]
            Wake::Do(Request::PressTray) => self.pressing = true,
            #[cfg(any(target_os = "macos", windows, feature = "tray"))]
            Wake::Chosen(chosen) => self.chosen(event_loop, chosen),
            #[cfg(target_arch = "wasm32")]
            Wake::Carried(carried) => self.carry(carried),
            Wake::Link(link) => self.follow_link(&link),
            #[cfg(not(target_arch = "wasm32"))]
            Wake::Started(started) => {
                if let Some(told) = &mut self.on_started {
                    told(&mut self.main.ui, &started);
                    self.main.redraw();
                }
            }
            #[cfg(target_os = "macos")]
            Wake::Reopened => {
                if !std::iter::once(&self.main).chain(&self.windows.panes).any(Pane::is_out) {
                    self.change(MAIN, Request::Visible(true));
                    self.change(MAIN, Request::Focus);
                }
            }
            Wake::Do(Request::Close) => event_loop.exit(),
            #[cfg(any(target_os = "macos", windows))]
            Wake::Do(Request::Menus(menus)) => {
                self.hear_menus();
                let Some(open) = &self.main.open else { return };
                if let Some(bar) = self.bar.take() {
                    bar.hide(&*open.window);
                }
                self.bar = Some(Bar::show(&menus, &self.main.settings.menu_words, &*open.window));
            }
            Wake::Do(request) => self.change(MAIN, request),
        }
    }
}

impl<M: Clone + 'static> Drop for Host<M> {
    /// The event loop has stopped, and its connection to the system is still open.
    fn drop(&mut self) {
        self.finish();
        #[cfg(feature = "tray")]
        self.tray.take();
        #[cfg(target_os = "linux")]
        self.wayland.take();
        self.windows.panes.clear();
        self.main.viewports.clear();
        self.main.open = None;
        self.graphics = None;
    }
}

impl<M: Clone + 'static> ApplicationHandler for Host<M> {
    fn resumed(&mut self, _event_loop: &dyn ActiveEventLoop) {
        // Before this there's no scene, and a window that's in none isn't shown.
        #[cfg(target_os = "ios")]
        self.begin(_event_loop);
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.see_preferences(MAIN);
    }

    fn can_create_surfaces(&mut self, _event_loop: &dyn ActiveEventLoop) {
        #[cfg(not(target_os = "ios"))]
        self.begin(_event_loop);
    }

    fn device_event(&mut self, _event_loop: &dyn ActiveEventLoop, _device: Option<DeviceId>, event: DeviceEvent) {
        let (DeviceEvent::PointerMotion { delta: (across, down) }, Some(held)) = (event, self.grabbed) else { return };
        // A browser's are made to be like the screen's, and a mouse's own are taken for logical ones.
        let scale = if cfg!(target_arch = "wasm32") { self.main.scale() / self.main.enlarged() } else { 1.0 };
        let by = Point::new(across as f32 / scale, down as f32 / scale);
        if let Some(raw) = &mut self.raw {
            raw(&mut self.main.ui, &RawInput::Moved { by });
        }
        // X11 can't keep it still, only inside.
        if held == CursorGrabMode::Confined
            && let Some(open) = &self.main.open
        {
            let place = LogicalPosition::new(self.main.pointer.x, self.main.pointer.y);
            open.window.set_cursor_position(place.into()).ok();
        }
    }

    /// The surface is taken away as the application is left, which nothing else tells of on Android.
    #[cfg(target_os = "android")]
    fn destroy_surfaces(&mut self, _event_loop: &dyn ActiveEventLoop) {
        self.main.let_go_of_gpu();
        self.main.covered = true;
        self.seeing = true;
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        while let Ok(wake) = self.hears.try_recv() {
            self.told(event_loop, wake);
        }
    }

    fn window_event(&mut self, event_loop: &dyn ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(at) = self.find(id) else { return };
        self.seeing |=
            matches!(event, WindowEvent::Focused(_) | WindowEvent::Occluded(_) | WindowEvent::SurfaceResized(_));
        let pane = self.pane(at);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(Open { window, access: Some(access), .. }) = &mut pane.open {
            access.adapter.follow(&**window, &event);
        }
        let scale = pane.scale();
        let input = (at == MAIN).then(|| raw_input(&event, self.main.pointer, &self.main.fingers, scale)).flatten();
        if let Some(input) = &input {
            let moves = self.moves();
            self.input.hear(input, heed(&mut self.main.ui, input, moves));
            if moves == Moves::Never {
                self.input.rest();
            }
        }
        if let Some(input) = input
            && let Some(raw) = &mut self.raw
            && raw(&mut self.main.ui, &input)
        {
            match input {
                RawInput::Pointer { position } => self.main.pointer = position,
                RawInput::Touch { finger, phase: RawTouch::Down, .. } => {
                    self.main.fingers.insert(finger);
                }
                RawInput::Touch { finger, phase: RawTouch::Up | RawTouch::Cancel, .. } => {
                    self.main.fingers.remove(&finger);
                }
                _ => {}
            }
            return;
        }
        let held_still = at == MAIN && self.grabbed.is_some();
        let pane = self.pane(at);
        let pointer = pane.pointer;
        let pen = pen_pressure();
        let mouse = |by: By| match by {
            By::Pen { pressure, .. } => (PointerKind::Pen, pressure),
            _ => (if pen.is_some() { PointerKind::Pen } else { PointerKind::Mouse }, pen),
        };
        match event {
            WindowEvent::CloseRequested => self.close_asked(event_loop, at),
            WindowEvent::DragEntered { id, position } => {
                let position = position.map(|position| pane.within(position));
                if event_loop.data_transfer(id).is_ok_and(|carried| carried.has_type(&TypeHint::UriList)) {
                    self.files_over(event_loop, at, id, position);
                } else {
                    event_loop.set_valid_dnd_actions(id, &[]).ok();
                }
            }
            WindowEvent::DragPosition { id, position, .. } => {
                let position = Some(pane.within(position));
                // It's told of again and again while they're held still.
                if pane.carrying.is_some_and(|before| before != position) {
                    self.files_over(event_loop, at, id, position);
                }
            }
            WindowEvent::DragLeft { .. } if pane.dropping.is_none() => self.carried_away(at),
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DragDropped { id, .. } if pane.carrying.is_some() => {
                pane.dropping = Some(id);
                if let Err(why) = event_loop.fetch_data_transfer(id, &TypeHint::UriList) {
                    log::error!("what was dropped can't be read: {why}");
                    pane.dropping = None;
                    self.carried_away(at);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DataTransferReceived { id, value, .. } if pane.dropping == Some(id) => {
                self.files_told(at, &*value);
            }
            WindowEvent::Occluded(covered) => pane.covered = covered,
            WindowEvent::ThemeChanged(_) => self.see_preferences(at),
            WindowEvent::Focused(focused) => {
                pane.focused = focused;
                self.see_preferences(at);
                // In a page it also moves between the canvas and its fields.
                if !focused && cfg!(not(target_arch = "wasm32")) {
                    self.handle(at, Event::LetGo);
                }
                if at == MAIN {
                    self.hold_pointer();
                }
            }
            // Changing a canvas's size clears it, so it's drawn again before the page next shows it.
            #[cfg(target_arch = "wasm32")]
            WindowEvent::SurfaceResized(_) => {
                pane.resizing = true;
                self.frame(event_loop, at);
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::SurfaceResized(size) => {
                if let Some(open) = &mut pane.open {
                    if let Screen::Gpu { surface, config, renderer } = &mut open.screen
                        && size.width > 0
                        && size.height > 0
                    {
                        let longest = renderer.device().limits().max_texture_dimension_2d;
                        (config.width, config.height) = (size.width.min(longest), size.height.min(longest));
                        surface.configure(renderer.device(), config);
                    }
                    draw_next(&*open.window);
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => pane.redraw(),
            WindowEvent::RedrawRequested => self.frame(event_loop, at),
            // It's brought back to where it was held, and only what the mouse itself says counts.
            WindowEvent::PointerMoved { source, .. }
                if held_still && !matches!(moved_by(&source), By::Finger { .. }) => {}
            WindowEvent::PointerEntered { position, kind, .. } if !matches!(kind, Pointed::Touch(_)) && !held_still => {
                let position = pane.within(position);
                (pane.pointer, pane.cursorless) = (position, false);
                let kind = if matches!(kind, Pointed::TabletTool(_)) { PointerKind::Pen } else { PointerKind::Mouse };
                self.handle(at, Event::PointerMove { pointer: PointerId::MOUSE, position, kind });
            }
            // It may have been on its way for a while, and where the pointer is now is looked for next.
            #[cfg(target_os = "macos")]
            WindowEvent::PointerMoved { source, .. }
                if pane.followed.is_some() && matches!(moved_by(&source), By::Mouse(_)) => {}
            WindowEvent::PointerMoved { position, source, .. } => {
                let position = pane.within(position);
                match moved_by(&source) {
                    By::Finger { finger, pressure } => {
                        self.finger(at, finger, TouchPhase::Moved, position, pressure);
                    }
                    by => {
                        let (kind, pressure) = mouse(by);
                        (pane.pointer, pane.cursorless) = (position, false);
                        self.pressed_by(at, PointerId::MOUSE, pressure);
                        self.handle(at, Event::PointerMove { pointer: PointerId::MOUSE, position, kind });
                    }
                }
            }
            WindowEvent::PointerLeft { position, kind, .. } => match taken(&kind, &pane.fingers) {
                Some(finger) => {
                    let position = position.map_or(pointer, |position| pane.within(position));
                    self.finger(at, finger, TouchPhase::Cancelled, position, None);
                }
                None if matches!(kind, Pointed::Touch(_)) => {}
                None => {
                    #[cfg(target_os = "macos")]
                    {
                        pane.followed = None;
                    }
                    self.handle(at, Event::PointerLeave);
                }
            },
            WindowEvent::PointerButton { state, button, position, .. } => {
                let (position, down) = (pane.within(position), state == ElementState::Pressed);
                let by = pressed_by(&button);
                pane.pressing = down && !matches!(by, By::Finger { .. });
                let (kind, pressure) = mouse(by);
                match by {
                    By::Finger { finger, pressure } => {
                        let phase = if down { TouchPhase::Started } else { TouchPhase::Ended };
                        self.finger(at, finger, phase, position, pressure);
                    }
                    By::Mouse(MouseButton::Left) | By::Pen { button: MouseButton::Left, .. } => {
                        // A held pointer is reported where it was held.
                        let position = if held_still { pointer } else { position };
                        self.pressed_by(at, PointerId::MOUSE, pressure);
                        self.handle(
                            at,
                            if down {
                                Event::PointerDown { pointer: PointerId::MOUSE, position, kind }
                            } else {
                                Event::PointerUp { pointer: PointerId::MOUSE, position }
                            },
                        );
                    }
                    By::Mouse(button) | By::Pen { button, .. } => {
                        let button = other_button(button);
                        self.handle(at, Event::Button { button, down, position: pointer, kind });
                        if down && button == PointerButton::Secondary {
                            self.handle(at, Event::Secondary { position: pointer });
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (notched, position) = (matches!(delta, MouseScrollDelta::LineDelta(..)), pointer);
                let delta = wheel(&delta, scale, pane.settings.wheel_step);
                let turned = if notched { Event::Notch { position, delta } } else { Event::Scroll { position, delta } };
                self.handle(at, turned);
            }
            WindowEvent::PinchGesture { delta, .. } => {
                self.handle(at, Event::Pinch { position: pointer, by: 1.0 + delta as f32 });
            }
            WindowEvent::ModifiersChanged(held) => {
                let state = held.state();
                pane.modifiers = Modifiers {
                    shift: state.shift_key(),
                    control: state.control_key(),
                    alt: state.alt_key(),
                    meta: state.meta_key(),
                };
                let modifiers = pane.modifiers;
                self.handle(at, Event::Modifiers(modifiers));
            }
            WindowEvent::Ime(Ime::Preedit(composing, _)) => {
                self.handle(at, Event::Compose(composing));
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.handle(at, Event::Compose(String::new()));
                self.handle(at, Event::Text(text));
            }
            WindowEvent::Ime(Ime::Disabled) => {
                self.handle(at, Event::Compose(String::new()));
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Released => {
                self.key_changed(at, &event);
            }
            #[cfg(target_arch = "wasm32")]
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // Letters go through the page's field and other keys don't, and they're to be taken in order.
                self.typed_in_page();
                self.typed(at, event);
                follow(self.main.typing_in_page(), false);
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => self.typed(at, event),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        // A controller doesn't wake the window, so it wakes itself to look, less often when none is connected. On a phone it
        // does, and what's held is all there is to look after.
        let now = Instant::now();
        let since = now.duration_since(self.last_pads).as_secs_f32();
        self.last_pads = now;
        self.read_pads(since.min(0.1));
        let connected = self.in_front() && self.pads.as_ref().is_some_and(Pads::any);
        let panes = std::iter::once(&mut self.main).chain(&mut self.windows.panes);
        let blinks = panes.filter(|pane| pane.open.is_some()).filter_map(|pane| pane.ui.blink(since));
        let pads = if cfg!(any(target_os = "ios", target_os = "android")) {
            self.pads_going.then_some(PAD_POLL)
        } else {
            self.pads.as_ref().map(|_| if connected { PAD_POLL } else { PAD_WATCH })
        };
        let mut waits: Vec<Duration> = blinks.map(Duration::from_secs_f32).chain(pads).collect();
        std::iter::once(&mut self.main).chain(&mut self.windows.panes).for_each(Pane::take_fetched);
        let panes = std::iter::once(&mut self.main).chain(&mut self.windows.panes);
        waits.extend(panes.filter_map(|pane| pane.due_in(now)));
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.look_at_phone();
        self.tell_showing();
        #[cfg(target_os = "macos")]
        waits.extend(self.let_through());
        #[cfg(target_os = "macos")]
        self.follow_mac_views();
        if let Some(idle) = &mut self.idle {
            idle(&mut self.main.ui);
        }
        let arrived = self.incoming.as_mut().map(|incoming| incoming(&mut self.main.ui));
        self.deliver(arrived.unwrap_or_default());
        #[cfg(any(target_os = "macos", windows))]
        if let Some(bar) = &mut self.bar {
            bar.items.update(&mut self.main.ui);
        }
        #[cfg(feature = "tray")]
        if let Some(tray) = &mut self.tray {
            tray.items.update(&mut self.main.ui);
            let place = tray.place();
            if self.pressing && (place.is_some() || cfg!(target_os = "linux")) {
                self.pressing = false;
                self.tell_tray(TrayEvent::Pressed(place));
            }
        }
        if let Some(every) = self.tick.as_mut().and_then(|tick| tick()) {
            // Counted from when the last was due and not from when it came, or each would be a little later.
            while self.ticked <= now {
                let behind = now.duration_since(self.ticked);
                self.ticked = if behind > every { now + every.max(SOONEST) } else { self.ticked + every.max(SOONEST) };
            }
            self.ticked = self.ticked.min(now + every.max(SOONEST));
            waits.push(self.ticked.duration_since(now));
        }
        if self.goes_on() {
            self.main.draw_another();
        } else {
            self.moved = false;
        }
        let panes = std::iter::once(&mut self.main).chain(&mut self.windows.panes);
        waits.extend(panes.filter_map(|pane| pane.draws_in(now)).filter(|wait| !wait.is_zero()));
        let next = waits.into_iter().min();
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, |wait| ControlFlow::WaitUntil(now + wait)));
        self.arrange(event_loop);
        for at in 0..=self.windows.panes.len() {
            self.keep_time(at, now);
        }
        for pane in std::iter::once(&mut self.main).chain(&mut self.windows.panes) {
            let due = pane.due_in(now).is_some_and(|due| due.is_zero());
            let draws = pane.draws_in(now).is_some_and(|wait| wait.is_zero());
            let Some(open) = &pane.open else { continue };
            // Windows can resize a window without asking for a redraw, as when its display changes.
            let size = pixels_of(&*open.window);
            let shown = size.width > 0 && size.height > 0;
            let resized = shown && pane.inner != (size.width, size.height);
            if resized || due || draws {
                draw_next(&*open.window);
                pane.asked_at.get_or_insert(now);
            }
        }
    }
}
