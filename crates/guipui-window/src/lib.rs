//! A window on winit and wgpu with a guipui interface in it. Falls back to the CPU with no GPU.
//!
//! [`app::run_app`] takes an [`app::App`], which is what most applications want. [`run`] is the shortest way to show something.
// Clippy asks for what is already so there.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]
// A page or a phone has one window, no tray and no menus of the system's, so what serves them goes unused.
#![cfg_attr(any(target_arch = "wasm32", target_os = "ios", target_os = "android"), allow(dead_code))]

#[cfg(not(target_arch = "wasm32"))]
mod address;
pub mod app;
#[cfg(feature = "testing")]
pub mod bench;
mod buzz;
#[cfg(feature = "dialogs")]
pub mod dialog;
#[cfg(not(target_arch = "wasm32"))]
pub mod folder;
#[cfg(not(target_arch = "wasm32"))]
mod handover;
pub mod held;
mod host;
mod input;
pub mod link;
mod logger;
#[cfg(target_os = "macos")]
pub mod mac_view;
#[cfg(any(target_os = "macos", windows, feature = "tray"))]
mod menus;
pub mod multi_window;
pub mod native;
pub mod pad;
mod pane;
#[cfg(any(target_os = "ios", target_os = "android", test))]
pub mod phone;
mod proxy;
mod reader;
mod screen;
pub mod shipped;
pub mod started;
mod steps;
pub mod store;
mod system;
#[cfg(feature = "tray")]
pub mod tray;
#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android", test))]
mod typed;
mod viewport;
mod visit;
#[cfg(target_arch = "wasm32")]
pub mod web;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(feature = "testing")]
use std::sync::mpsc::Sender;
use std::time::Duration;

use guipui::element::Element;
use guipui::event::{Event, Key};
use guipui::file::File;
#[cfg(feature = "tray")]
use guipui::geometry::Rect;
use guipui::geometry::{Point, Size};
use guipui::menu::Menu;
use guipui::paint::Color;
use guipui::paint::display::Hints;
use guipui::paint::image::{ImageId, Pixmap};
use guipui::platform::Preferences;
use guipui::text::TextMeasure;
use guipui::text::fonts::Fonts;
use guipui::ui::{Options, Ui};
use guipui_host::{LINE_PIXELS, default_families};
#[cfg(target_os = "ios")]
use winit::event::TouchPhase;
use winit::event_loop::EventLoop;
#[cfg(target_os = "android")]
use winit::platform::android::EventLoopBuilderExtAndroid;
#[cfg(target_os = "macos")]
use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

#[cfg(all(feature = "testing", feature = "dialogs", not(target_arch = "wasm32")))]
use crate::dialog::DialogAsked;
#[cfg(not(target_arch = "wasm32"))]
use crate::handover::first;
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", target_arch = "wasm32")))]
use crate::handover::{hand_over, listen};
use crate::held::{Input, Moves};
use crate::host::{Failed, Host};
use crate::link::Link;
#[cfg(not(target_arch = "wasm32"))]
use crate::link::address_among;
#[cfg(not(target_arch = "wasm32"))]
use crate::link::is_scheme;
#[cfg(target_os = "macos")]
use crate::mac_view::{Call, Saying};
#[cfg(any(target_os = "macos", windows, feature = "tray"))]
use crate::menus::items::Chosen;
use crate::multi_window::Windows;
#[cfg(feature = "testing")]
use crate::native::{Called, Hears};
use crate::pad::{Pad, PadButton, usual};
#[cfg(target_os = "android")]
use crate::phone::android::activity;
#[cfg(target_os = "ios")]
use crate::phone::ios;
#[cfg(any(target_os = "ios", target_os = "android"))]
use crate::phone::views::{self, Saying};
use crate::proxy::Proxy;
use crate::reader::Event as AccessEvent;
use crate::started::Started;
#[cfg(target_arch = "wasm32")]
use crate::system::carry::Carried;
#[cfg(target_os = "macos")]
use crate::system::links::Links;
#[cfg(target_os = "macos")]
use crate::system::macos::quitting::Quitting;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use crate::system::stopped;
#[cfg(feature = "tray")]
use crate::tray::{OnTray, Tray};
#[cfg(target_arch = "wasm32")]
use crate::web::prepare;

/// Inter, with its latin, greek and cyrillic letters. A phone and a page write the interface in it when `Window::fonts` is
/// empty. Give it along with others to keep it as the usual font.
pub const INTER: &[u8] = include_bytes!("../fonts/Inter.ttf");

/// Whether the system shows `Window::menus` itself, which it does on macOS and Windows and nowhere else. What these pages say
/// it is comes from the system they were made on.
pub const NATIVE_MENUS: bool = cfg!(any(target_os = "macos", windows));

/// What a phone writes its clock in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Clock {
    /// Whichever of the two shows on `Window::background`.
    #[default]
    ByBackground,
    Black,
    White,
}

/// What a phone lets a finger feel. Each is the system's own, so it's as strong as it is everywhere else on that phone,
/// and nothing at all if its owner has turned that off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Buzz {
    /// Going past something, as on a wheel of numbers.
    Tick,
    /// Something small has been touched or put down.
    Tap,
    /// Something has met something else.
    Bump,
    /// As `Bump`, with some weight to it.
    Thud,
    Success,
    Warning,
    Failure,
}

/// When a window that's changing draws another frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Frames {
    /// Each time the screen can show one.
    #[default]
    WithScreen,
    /// As soon as the last is done, though part of one can be seen with part of the next. A browser goes with the screen all
    /// the same.
    Free,
    /// With the screen, but no more than this many a second, to spare a battery.
    AtMost(u32),
}

/// How much larger an interface is than others are on the same screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    /// As in an application's settings, with 1 as usual.
    pub by: f32,
    /// The size of window it was designed for, as a game is. In another it's larger or smaller to match, as well as `by`.
    pub designed_for: Option<Size>,
    /// How small and how large that can make it.
    pub least: f32,
    pub most: f32,
}

impl Default for Zoom {
    fn default() -> Zoom {
        Zoom { by: 1.0, designed_for: None, least: 0.5, most: 4.0 }
    }
}

impl Zoom {
    /// In a window this large, in logical pixels.
    fn at(&self, window: Size) -> f32 {
        let fits = |size: Size| (window.width / size.width.max(1.0)).min(window.height / size.height.max(1.0));
        let matched = self.designed_for.map_or(1.0, |size| fits(size).max(self.least).min(self.most));
        (matched * self.by).max(0.1)
    }
}

/// How a window opens. Begin with `..Window::default()`.
pub struct Window {
    /// In the title bar, and on the tab of a browser.
    pub title: String,
    /// The size it opens at, in logical pixels.
    pub width: u32,
    pub height: u32,
    /// The folder that pictures given by a path are in. Without one they come from what's [`shipped`], which a phone and a
    /// page have too.
    pub assets: Option<PathBuf>,
    /// The whole interface is written in the first, unless it asks for another by name. `families` then goes unused.
    pub fonts: Vec<Vec<u8>>,
    /// Used only by what asks for one by name with `.font(..)`, as an icon is. They leave the interface's own font as it is.
    pub extra_fonts: Vec<Vec<u8>>,
    /// Uses the computer's fonts for letters that `fonts` don't have.
    pub system_fonts: bool,
    /// Fonts to write the interface in, by name: the first of them that there is. Inter is asked for first, which a phone
    /// always has from guipui, and a computer only if it's installed. `["System Font", "Roboto"]` is a phone's own.
    pub families: Vec<String>,
    /// Fits letters to the pixels, which is sharper on a screen that isn't dense.
    pub hinting: bool,
    /// Draws bars on what scrolls.
    pub scrollbars: bool,
    /// How the interface behaves.
    pub options: Options,
    /// How tooltips look, or None for none.
    pub hints: Option<Hints>,
    /// Before the first frame, while it's resized, and behind everything.
    pub background: Color,
    pub clock: Clock,
    /// How many pixels there are to a logical one, in place of what the screen says.
    pub scale: Option<f32>,
    pub zoom: Zoom,
    /// Opens filling the screen. A phone's clock and buttons hide until a swipe from an edge, as for a game.
    pub fullscreen: bool,
    /// Has the system's title bar and border.
    pub decorated: bool,
    /// Can be made larger and smaller by the user.
    pub resizable: bool,
    /// Shows what's behind through a `background` that's partly clear. Needs a GPU.
    pub transparent: bool,
    /// Stays over other windows.
    pub on_top: bool,
    /// Shows on every desktop, and stays out of Mission Control, on a Mac.
    pub every_desktop: bool,
    /// Off leaves the application in front there as this is shown and pressed, on a Mac. A field in it takes the keyboard while
    /// it has the focus, and so does what has `on_dismiss` while it's open.
    pub takes_focus: bool,
    /// Presses, scrolling and dragged files go to what's behind wherever nothing in the interface takes them, as beside
    /// something that floats with no window to be seen. Only on a Mac.
    pub passes_through: bool,
    /// Off opens it hidden, for `Request::Visible` to show.
    pub visible: bool,
    /// Draws behind a phone's clock and camera too, where only the background is otherwise. Pad what has to be clear of
    /// them with `cx.safe_area()`.
    pub fills_edges: bool,
    /// Off keeps it out of the Dock or the taskbar.
    pub in_dock: bool,
    /// Where its top left corner goes, in logical pixels of the desktop.
    pub position: Option<Point>,
    /// The screen to open in the middle of, by its id in `windows.displays()`.
    pub display: Option<u32>,
    /// Covers the whole of that screen, menu bar and all.
    pub cover: bool,
    pub frames: Frames,
    /// Draws on the CPU, which takes less memory and more work.
    pub software: bool,
    /// For Windows and Linux. A Mac shows the bundle's.
    pub icon: Option<Icon>,
    /// Off hides the interface from screen readers, for an application that describes itself to them.
    pub accessible: bool,
    /// Types through an unseen text field of the page's in a browser. Without it there's no keyboard on a phone, no
    /// corrections and no composed letters.
    pub page_typing: bool,
    /// Keeps the address of an `App` after a `#`, for a host that can't give the page at every path. Only in a browser.
    pub hash_links: bool,
    /// Yours for links, as `ourapp` is in `ourapp://people/3`, which `App::link` is told of. The system has to be told that
    /// it's yours as you're installed: in the `Info.plist` of a Mac's bundle, the registry, or a `.desktop` file.
    pub scheme: Option<String>,
    /// Gives a link with your scheme to the copy that's already open and brings that to the front, rather than opening
    /// another. A Mac does so whatever this says.
    pub links_reuse_window: bool,
    /// A name of your own, such as `com.example.pages`, that lets only one copy of the application be open at a time for
    /// each user. Another that's started brings the open one's window to the front, which is told of it by
    /// `App::started_again`, and ends without making anything. Does nothing in a browser.
    pub only_copy: Option<String>,
    /// Shows how things are laid out on F12, and how long they take on Shift and F12.
    pub inspector: bool,
    /// Lets game controllers move the focus and press things. Looking for them wakes the application twice a second,
    /// except on a phone, which tells of them.
    pub controllers: bool,
    /// What each button of a controller does. `pad::usual` moves the focus with the arrows, presses with the lowest
    /// button and goes back with the rightmost.
    pub pad_events: fn(PadButton) -> Option<Event>,
    /// How far one notch of a mouse's wheel scrolls, in logical pixels.
    pub wheel_step: f32,
    /// The menu bar's, where `NATIVE_MENUS` is true.
    pub menus: Vec<Menu>,
    /// The words in the menus a Mac always has.
    pub menu_words: MenuWords,
    /// An icon beside the clock.
    #[cfg(feature = "tray")]
    pub tray: Option<Tray>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuWords {
    pub about: String,
    pub services: String,
    pub hide: String,
    pub hide_others: String,
    pub show_all: String,
    pub quit: String,
    pub window: String,
    pub minimize: String,
    pub zoom: String,
    pub fullscreen: String,
    pub bring_all_to_front: String,
}

impl Default for MenuWords {
    fn default() -> MenuWords {
        MenuWords {
            about: "About".to_owned(),
            services: "Services".to_owned(),
            hide: "Hide".to_owned(),
            hide_others: "Hide Others".to_owned(),
            show_all: "Show All".to_owned(),
            quit: "Quit".to_owned(),
            window: "Window".to_owned(),
            minimize: "Minimize".to_owned(),
            zoom: "Zoom".to_owned(),
            fullscreen: "Toggle Full Screen".to_owned(),
            bring_all_to_front: "Bring All to Front".to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl From<Pixmap> for Icon {
    fn from(picture: Pixmap) -> Icon {
        Icon { rgba: picture.to_straight().data, width: picture.width, height: picture.height }
    }
}

impl From<Arc<Pixmap>> for Icon {
    fn from(picture: Arc<Pixmap>) -> Icon {
        Pixmap::clone(&picture).into()
    }
}

impl Window {
    /// The fonts this window shows its words in, for pictures and tests to have the same.
    pub fn load_fonts(&self) -> Fonts {
        let fonts = Fonts::new();
        fonts.set_hinting(self.hinting);
        let own = !self.fonts.is_empty();
        for font in &self.fonts {
            fonts.load(font.clone());
        }
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        if !own {
            fonts.load(INTER.to_vec());
        }
        if self.system_fonts && !cfg!(target_arch = "wasm32") {
            fonts.load_system_fonts();
            if !own {
                let families: Vec<&str> = self.families.iter().map(String::as_str).collect();
                fonts.prefer(&families);
            }
        }
        for font in &self.extra_fonts {
            fonts.load(font.clone());
        }
        fonts
    }
}

impl Default for Window {
    fn default() -> Window {
        Window {
            title: "guipui".to_owned(),
            width: 1280,
            height: 800,
            assets: None,
            fonts: Vec::new(),
            extra_fonts: Vec::new(),
            system_fonts: true,
            families: default_families(),
            hinting: true,
            scrollbars: true,
            options: Options { tab_moves_focus: true, ..Options::default() },
            hints: Some(Hints::default()),
            background: Color::BLACK,
            clock: Clock::ByBackground,
            scale: std::env::var("GUIPUI_SCALE").ok().and_then(|scale| scale.parse().ok()),
            zoom: Zoom::default(),
            fullscreen: std::env::var_os("GUIPUI_FULLSCREEN").is_some(),
            decorated: true,
            resizable: true,
            transparent: false,
            on_top: false,
            every_desktop: false,
            takes_focus: true,
            passes_through: false,
            visible: true,
            fills_edges: false,
            in_dock: true,
            position: None,
            display: None,
            cover: false,
            frames: Frames::default(),
            software: std::env::var_os("GUIPUI_SOFTWARE").is_some(),
            icon: None,
            accessible: true,
            page_typing: true,
            hash_links: false,
            scheme: None,
            links_reuse_window: true,
            only_copy: None,
            inspector: cfg!(debug_assertions),
            controllers: true,
            pad_events: usual,
            wheel_step: LINE_PIXELS,
            menus: Vec::new(),
            menu_words: MenuWords::default(),
            #[cfg(feature = "tray")]
            tray: None,
        }
    }
}

/// Given the seconds since opening and since the last frame. Returns true to quit.
pub type EachFrame<M> = Box<dyn FnMut(&mut Ui<M>, f32, f32) -> bool>;

pub type Between<M> = Box<dyn FnMut(&mut Ui<M>)>;

pub type Incoming<M> = Box<dyn FnMut(&mut Ui<M>) -> Vec<M>>;

/// Wakes the window from another thread.
#[derive(Clone)]
pub struct Waker(Wakes);

/// What an application in a test asks of the system.
#[cfg(feature = "testing")]
enum Asked {
    Window(Request),
    Call(Called),
    Hears(String, Hears),
    #[cfg(all(feature = "dialogs", not(target_arch = "wasm32")))]
    Dialog(DialogAsked),
}

#[derive(Clone)]
enum Wakes {
    Window(Proxy),
    #[cfg(feature = "testing")]
    Bench(Sender<Asked>),
}

impl Waker {
    pub fn wake(&self) {
        match &self.0 {
            Wakes::Window(window) => drop(window.send(Wake::Look)),
            #[cfg(feature = "testing")]
            Wakes::Bench(_) => {}
        }
    }

    pub fn request(&self, request: Request) {
        match &self.0 {
            Wakes::Window(window) => drop(window.send(Wake::Do(request))),
            #[cfg(feature = "testing")]
            Wakes::Bench(asked) => drop(asked.send(Asked::Window(request))),
        }
    }
}

#[derive(Debug)]
enum Wake {
    Look,
    #[cfg(target_arch = "wasm32")]
    Pasted,
    #[cfg(target_arch = "wasm32")]
    Resized,
    #[cfg(target_arch = "wasm32")]
    Typed,
    #[cfg(target_arch = "wasm32")]
    Announce,
    #[cfg(target_arch = "wasm32")]
    LetGo,
    #[cfg(target_arch = "wasm32")]
    PointerHeld(bool),
    #[cfg(target_arch = "wasm32")]
    Composing(String),
    #[cfg(any(target_arch = "wasm32", target_os = "linux"))]
    Preferences,
    Link(Link),
    #[cfg(not(target_arch = "wasm32"))]
    Started(Started),
    Do(Request),
    Access(AccessEvent),
    #[cfg(any(target_os = "macos", windows, feature = "tray"))]
    Chosen(Chosen),
    #[cfg(feature = "tray")]
    TrayPressed(Option<Rect>),
    #[cfg(target_arch = "wasm32")]
    Carried(Carried),
    #[cfg(any(target_os = "ios", target_os = "android"))]
    View(Saying),
    #[cfg(target_os = "ios")]
    Finger(TouchPhase, Point),
    /// How far the keyboard slid the caret, or that it let go of it.
    #[cfg(target_os = "ios")]
    Slid(Option<Point>),
    #[cfg(target_os = "macos")]
    Reopened,
    #[cfg(target_os = "macos")]
    PressedElsewhere,
    #[cfg(target_os = "macos")]
    MacView(Saying),
    /// Of the view with this key.
    #[cfg(target_os = "macos")]
    AskMacView(String, Call),
}

/// What an application can ask of its window while it's open, through a `Handle`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Request {
    Title(String),
    Visible(bool),
    Focus,
    Minimize,
    Maximize(bool),
    Move(Point),
    Resize(Size),
    Fullscreen(bool),
    Cover(bool),
    OnTop(bool),
    ClickThrough(bool),
    /// What `Window::background` is from now on. A phone writes its clock in whichever of black and white shows on it.
    Background(Color),
    /// What `Window::clock` is from now on, as when the page under it changes.
    Clock(Clock),
    /// What `Window::frames` is from now on.
    Frames(Frames),
    /// What `Window::zoom` is from now on.
    Zoom(Zoom),
    /// Hides the mouse's pointer and keeps it where it is, as for looking round in a game. How far the mouse moves is told by
    /// `RawInput::Moved`. It's let go of while another window is in front. A browser only does it soon after a press, and
    /// Escape there lets go of it for good, which `RawInput::Held` tells of.
    HoldPointer(bool),
    /// Lets the finger feel something, on a phone and on a page in Android's browsers. Nothing happens elsewhere.
    Buzz(Buzz),
    Drag,
    /// Opens a web page in the browser, or begins a letter with `mailto:`. In a browser it leaves for it.
    Visit(String),
    /// Opens the file manager with this file picked out. Nothing happens in a browser.
    ShowFile(PathBuf),
    /// Saves what the window shows in its next frame as a PNG, viewports and all. Nothing happens in a browser.
    SavePicture(PathBuf),
    Menus(Vec<Menu>),
    #[cfg(feature = "tray")]
    Tray(Option<Tray>),
    /// Tells `App::tray` that the icon was pressed, and where it is, as if the user had. It doesn't open the menu.
    #[cfg(feature = "tray")]
    PressTray,
    Close,
}

pub const VIEWPORT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Draws what's shown in a `viewport(id)` element with wgpu.
pub trait Viewport {
    /// The target keeps its picture, so draw only when something changed or `frame.fresh`. Returns true to draw
    /// again straight away.
    fn draw(&mut self, frame: &ViewportFrame) -> bool;

    /// How many of the screen's pixels it's drawn with along each side, where 1 is all of them. A phone has more than a
    /// scene needs, and a GPU with fewer to fill is quicker and cooler: at 0.67 there's less than half as much to do.
    fn sharpness(&self) -> f32 {
        1.0
    }
}

pub struct ViewportFrame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub target: &'a wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    /// How many pixels there are to each of the interface's. `Viewport::sharpness` changes it along with the size.
    pub scale: f32,
    /// Since the window's last frame, and never more than a tenth.
    pub seconds: f32,
    pub fresh: bool,
    /// Whatever was made with an earlier device has to be made again. That's so in the first frame, and after the GPU
    /// has been reset.
    pub new_device: bool,
    pub(crate) pictures: &'a RefCell<Vec<(ImageId, wgpu::TextureView)>>,
}

impl ViewportFrame<'_> {
    /// Another picture to draw into, for a `viewport` of this id to show wherever the interface likes, as with the icons of a
    /// hundred models. It keeps what's drawn, so draw it once and then only as it changes. Each has to be made again when
    /// there's a `new_device`. It's of `VIEWPORT_FORMAT`, and pixels can be written to its `texture()` too.
    pub fn picture(&self, id: ImageId, width: u32, height: u32) -> wgpu::TextureView {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("guipui picture"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: VIEWPORT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.pictures.borrow_mut().push((id, view.clone()));
        view
    }
}

/// What `App` is made with, as closures.
pub struct Hooks<M: Clone + 'static> {
    pub each_frame: Option<EachFrame<M>>,
    /// When frames follow one another, each with a call of `frame`. Asked again each time anything happens.
    pub moves: Option<AskMoves>,
    pub frame: Option<OnFrame<M>>,
    pub idle: Option<Between<M>>,
    /// Runs `idle` at least this often. Asked again each time anything
    /// happens. Without it, `idle` waits for something to happen or for a `Waker`.
    pub tick: Option<Tick>,
    pub incoming: Option<Incoming<M>>,
    /// Asked when the user closes the window. Returns false to keep it open.
    pub close_requested: Option<CloseRequested<M>>,
    pub closing: Option<Between<M>>,
    pub dropped: Option<Dropped<M>>,
    pub windows: Option<OnWindows<M>>,
    #[cfg(feature = "tray")]
    pub tray: Option<OnTray<M>>,
    pub raw: Option<Raw<M>>,
    pub pads: Option<OnPads<M>>,
    pub preferences: Option<OnPreferences<M>>,
    /// A link into the application was followed, while it runs.
    pub link: Option<OnLink<M>>,
    /// Another copy was started, and this is the only one that may be open.
    pub started_again: Option<OnStarted<M>>,
    pub showing: Option<OnShowing<M>>,
    pub resized: Option<OnResized<M>>,
    pub viewports: Vec<(ImageId, Box<dyn Viewport>)>,
}

impl<M: Clone + 'static> Default for Hooks<M> {
    fn default() -> Hooks<M> {
        Hooks {
            each_frame: None,
            moves: None,
            frame: None,
            idle: None,
            tick: None,
            incoming: None,
            close_requested: None,
            closing: None,
            dropped: None,
            windows: None,
            #[cfg(feature = "tray")]
            tray: None,
            raw: None,
            pads: None,
            preferences: None,
            link: None,
            started_again: None,
            showing: None,
            resized: None,
            viewports: Vec::new(),
        }
    }
}

pub type OnLink<M> = Box<dyn FnMut(&mut Ui<M>, &Link)>;

/// Whether the user can see any of the application, and is using it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Showing {
    /// False once every window is hidden or minimised, or on a Mac entirely behind others. In a browser it's while another
    /// tab is shown. Wayland never says.
    pub seen: bool,
    /// Whether one of its windows has the keyboard.
    pub focused: bool,
}

impl Showing {
    /// As it is until told otherwise.
    pub const AT_FIRST: Showing = Showing { seen: true, focused: false };
}

/// Returns whether to `show` what's new.
pub type OnResized<M> = Box<dyn FnMut(&mut Ui<M>, Size) -> bool>;

pub type OnShowing<M> = Box<dyn FnMut(&mut Ui<M>, Showing)>;

pub type OnStarted<M> = Box<dyn FnMut(&mut Ui<M>, &Started)>;

pub type Tick = Box<dyn FnMut() -> Option<Duration>>;

/// Asked whether anything of the application's own is moving.
pub type AskMoves = Box<dyn FnMut() -> Moves>;

/// Given the seconds since the last frame.
pub type OnFrame<M> = Box<dyn FnMut(&mut Ui<M>, f32, &mut Input)>;

/// What the user is doing that would close the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// The window's close button, or the keys that do the same.
    Window,
    /// Quit in a Mac's application menu or its Dock, or Command and Q.
    Quit,
    /// A Mac is logging out, restarting or shutting down, and staying open stops that.
    System,
}

pub type CloseRequested<M> = Box<dyn FnMut(&mut Ui<M>, Closing) -> bool>;

pub type OnWindows<M> = Box<dyn FnMut(&mut Windows<M>)>;

pub type Dropped<M> = Box<dyn FnMut(&mut Ui<M>, File)>;

/// Returns true to keep the input from the interface.
pub type Raw<M> = Box<dyn FnMut(&mut Ui<M>, &RawInput) -> bool>;

/// Told as the window opens and as they change, for an application that keeps its own theme. Components have
/// `cx.preferences()`.
pub type OnPreferences<M> = Box<dyn FnMut(&Preferences) -> Option<M>>;

/// Returns true to keep the controllers from moving the focus and pressing things, until next called.
pub type OnPads<M> = Box<dyn FnMut(&mut Ui<M>, &[Pad]) -> bool>;

/// What a person did, before the interface has made anything of it. Match with `..`, as more may be told of each. A test
/// makes its own with `RawInput::key` and the others.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum RawInput {
    Pointer {
        position: Point,
    },
    #[non_exhaustive]
    Button {
        button: RawButton,
        down: bool,
        position: Point,
    },
    #[non_exhaustive]
    Wheel {
        delta: Point,
        position: Point,
    },
    #[non_exhaustive]
    Key {
        key: RawKey,
        down: bool,
        repeat: bool,
        text: Option<String>,
        /// Which key of the keyboard it is whatever it's marked with, by the name browsers have for it, such as `KeyW`,
        /// `ShiftLeft` or `Numpad1`. Use it for keys that are played with by where they are.
        place: String,
    },
    /// A finger on a touch screen. Each has a number while it's down.
    #[non_exhaustive]
    Touch {
        finger: u64,
        phase: RawTouch,
        position: Point,
    },
    /// How far the mouse went, in logical pixels, while the pointer is held by `Request::HoldPointer`.
    Moved {
        by: Point,
    },
    /// The pointer began or stopped being held.
    Held(bool),
    /// Keys that were down when it's lost never come up.
    Focus(bool),
}

impl RawInput {
    pub fn button(button: RawButton, down: bool, position: Point) -> RawInput {
        RawInput::Button { button, down, position }
    }

    pub fn wheel(delta: Point, position: Point) -> RawInput {
        RawInput::Wheel { delta, position }
    }

    /// Pressed once or let go of. If it's a letter or a space it types that.
    pub fn key(key: RawKey, place: &str, down: bool) -> RawInput {
        let text = match key {
            RawKey::Known(Key::Character(letter)) => Some(letter.to_string()),
            RawKey::Known(Key::Space) => Some(" ".to_owned()),
            _ => None,
        };
        RawInput::Key { key, down, repeat: false, text: text.filter(|_| down), place: place.to_owned() }
    }

    pub fn touch(finger: u64, phase: RawTouch, position: Point) -> RawInput {
        RawInput::Touch { finger, phase, position }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RawButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RawTouch {
    Down,
    Move,
    Up,
    /// The system took it, as for a swipe of its own.
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RawKey {
    Known(Key),
    Insert,
    Shift,
    Control,
    Alt,
    Meta,
    Other,
}

type OnMessage<M> = Box<dyn FnMut(&mut Ui<M>, M)>;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RunError {
    /// There may be no display, as over SSH.
    CannotStart(String),
    Stopped(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::CannotStart(why) => write!(formatter, "windows can't be opened here: {why}"),
            RunError::Stopped(why) => write!(formatter, "the window stopped: {why}"),
        }
    }
}

impl std::error::Error for RunError {}

/// The shortest way to open a window. `on_message` changes the application and sets a new root.
pub fn run<M: Clone + 'static>(
    window: Window,
    root: Element<M>,
    on_message: impl FnMut(&mut Ui<M>, M) + 'static,
) -> Result<(), RunError> {
    run_each_frame(window, root, on_message, None)
}

pub fn run_each_frame<M: Clone + 'static>(
    window: Window,
    root: Element<M>,
    on_message: impl FnMut(&mut Ui<M>, M) + 'static,
    each_frame: Option<EachFrame<M>>,
) -> Result<(), RunError> {
    run_hooked(window, root, on_message, |_| Hooks { each_frame, ..Hooks::default() })
}

pub fn run_hooked<M: Clone + 'static>(
    window: Window,
    root: Element<M>,
    on_message: impl FnMut(&mut Ui<M>, M) + 'static,
    hooks: impl FnOnce(Waker) -> Hooks<M>,
) -> Result<(), RunError> {
    start(window, move |waker, _| Parts { root, on_message: Box::new(on_message), hooks: hooks(waker) })
}

struct Parts<M: Clone + 'static> {
    root: Element<M>,
    on_message: OnMessage<M>,
    hooks: Hooks<M>,
}

#[cfg(not(target_arch = "wasm32"))]
fn own_scheme(window: &Window) -> Option<String> {
    window.scheme.as_ref().filter(|scheme| is_scheme(scheme)).map(|scheme| scheme.to_ascii_lowercase())
}

fn start<M: Clone + 'static>(
    mut window: Window,
    parts: impl FnOnce(Waker, &mut Window) -> Parts<M>,
) -> Result<(), RunError> {
    logger::stand_in();
    #[cfg(not(target_arch = "wasm32"))]
    let first = match window.only_copy.as_ref().filter(|_| !cfg!(any(target_os = "ios", target_os = "android"))) {
        Some(name) => match first(&format!("only-{name}"), &Started::now().written()) {
            Some(first) => Some(first),
            None => return Ok(()),
        },
        None => None,
    };
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", target_arch = "wasm32")))]
    let scheme = own_scheme(&window);
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", target_arch = "wasm32")))]
    let followed = scheme.as_ref().and_then(|scheme| address_among(scheme, std::env::args_os().skip(1)));
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", target_arch = "wasm32")))]
    let reused = scheme.filter(|_| window.links_reuse_window && first.is_none());
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", target_arch = "wasm32")))]
    if let (Some(scheme), Some(address)) = (&reused, &followed)
        && hand_over(scheme, address)
    {
        return Ok(());
    }
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "ios")]
    ios::prepare();
    #[cfg(target_os = "android")]
    if let Some(activity) = activity() {
        builder.with_android_app(activity);
    }
    #[cfg(target_os = "macos")]
    {
        // It quits without asking, and guipui has its own.
        builder.with_default_menu(false);
        if !window.in_dock {
            builder.with_activation_policy(ActivationPolicy::Accessory);
        }
        if !window.takes_focus {
            builder.with_activate_ignoring_other_apps(false);
        }
    }
    let event_loop = builder.build().map_err(|why| RunError::CannotStart(why.to_string()))?;
    // Kept until everything below has been dropped: on Wayland, freeing what's on the GPU after the connection has closed
    // crashes, and the event loop closes it as it returns.
    let _connection = event_loop.owned_display_handle();
    let (proxy, hears) = Proxy::new(event_loop.create_proxy());
    #[cfg(target_arch = "wasm32")]
    prepare(proxy.clone(), window.hash_links);
    #[cfg(target_os = "ios")]
    ios::hear(proxy.clone());
    #[cfg(any(target_os = "ios", target_os = "android"))]
    views::hear(proxy.clone());
    #[cfg(target_os = "macos")]
    mac_view::hear(proxy.clone());
    #[cfg(target_os = "macos")]
    let links = window.scheme.as_ref().and_then(|_| Links::hear(proxy.clone()));
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", target_arch = "wasm32")))]
    {
        if let Some(address) = &followed {
            let _ = proxy.clone().send(Wake::Link(Link::parse(address)));
        }
        if let Some(scheme) = &reused {
            let proxy = proxy.clone();
            listen(scheme, move |address| {
                let shown = [Wake::Do(Request::Visible(true)), Wake::Do(Request::Focus)];
                for wake in [Wake::Link(Link::parse(address))].into_iter().chain(shown) {
                    let _ = proxy.send(wake);
                }
            });
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(first) = first {
        let (proxy, scheme) = (proxy.clone(), own_scheme(&window));
        first.listen(move |said| {
            let Some(started) = Started::read(said) else { return };
            let link = scheme.as_ref().and_then(|scheme| address_among(scheme, started.arguments.iter().cloned()));
            let told = link.map_or(Wake::Started(started), |address| Wake::Link(Link::parse(&address)));
            for wake in [told, Wake::Do(Request::Visible(true)), Wake::Do(Request::Focus)] {
                let _ = proxy.send(wake);
            }
        });
    }
    let waker = Waker(Wakes::Window(proxy.clone()));
    let Parts { root, on_message, hooks } = parts(waker, &mut window);
    let fonts = window.load_fonts();
    let failed = Failed::default();
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Err(why) = stopped::listen(proxy.clone()) {
        log::warn!("being asked to stop won't be heard: {why}");
    }
    let host = Host::new(window, root, fonts, on_message, hooks, (proxy, hears), failed.clone());
    #[cfg(target_os = "macos")]
    let (host, _quitting) = Quitting::hear(host);
    let host = Box::new(host);
    #[cfg(target_arch = "wasm32")]
    match event_loop.into_register() {
        Ok(page) => page.register_app(host),
        Err(_) => return Err(RunError::CannotStart("the page has no event loop".to_owned())),
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let ran = event_loop.run_app(host);
        #[cfg(target_os = "macos")]
        if links.is_some() {
            Links::stop();
        }
        ran.map_err(|why| RunError::Stopped(why.to_string()))?;
        if let Some(why) = failed.take() {
            return Err(why);
        }
    }
    Ok(())
}
