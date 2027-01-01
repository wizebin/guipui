use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use guipui::element::Element;
use guipui::event::Modifiers;
#[cfg(any(target_os = "ios", target_os = "android"))]
use guipui::geometry::Insets;
#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
use guipui::geometry::Rect;
use guipui::geometry::{Point, Size};
#[cfg(target_os = "macos")]
use guipui::native::Natives;
use guipui::paint::Color;
use guipui::paint::display::{DrawCommand, Scrollbars};
use guipui::paint::image::{ImageId, ImageSource, Pixmap};
use guipui::paint::raster::rasterize_over;
use guipui::platform::Cursor;
use guipui::profile::{self, Phase};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
#[cfg(target_arch = "wasm32")]
use guipui::ui::edit::Typing;
use guipui_accesskit::window::bridge::Bridge;
use guipui_gpu::atlas::PACKED_LIMIT;
use guipui_gpu::mesh::Picture;
#[cfg(not(target_arch = "wasm32"))]
use guipui_host::clipboard::SystemClipboard;
use guipui_wgpu::Drawing;
use web_time::{Duration, Instant};
use winit::cursor::Cursor as WindowCursor;
use winit::data_transfer::DataTransferId;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::icon::RgbaIcon;
use winit::monitor::{Fullscreen, MonitorHandle};
#[cfg(target_os = "macos")]
use winit::platform::macos::WindowAttributesMacOS;
#[cfg(target_arch = "wasm32")]
use winit::platform::web::WindowAttributesWeb;
#[cfg(windows)]
use winit::platform::windows::WindowAttributesWindows;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use winit::window::{ImeCapabilities, ImeEnableRequest};
use winit::window::{ImeRequest, ImeRequestData, Window as WinitWindow, WindowAttributes, WindowId, WindowLevel};

use crate::app::Handle;
use crate::input::cursor_icon;
#[cfg(target_os = "macos")]
use crate::mac_view::{MacViews, names};
use crate::multi_window::{find, size_of};
#[cfg(target_os = "android")]
use crate::phone::android::{self, covered, fill_screen, keyboard, safe_area, show_clock_on};
#[cfg(target_os = "ios")]
use crate::phone::ios::{self, covered, fill_screen, keyboard, safe_area, show_clock_on};
#[cfg(target_os = "ios")]
use crate::phone::reader;
#[cfg(any(target_os = "ios", target_os = "android"))]
use crate::phone::views::Views;
use crate::proxy::Proxy;
#[cfg(not(target_arch = "wasm32"))]
use crate::reader::asks::Asks;
#[cfg(not(target_arch = "wasm32"))]
use crate::reader::system::Adapter;
use crate::screen::{Frame, Graphics, Screen, Shared, draw_next, pixels_of, present, present_mode, view_format};
#[cfg(not(target_arch = "wasm32"))]
use crate::screen::{cpu_screen, gpu_screen};
use crate::steps::Steps;
use crate::store::check;
#[cfg(target_os = "macos")]
use crate::system::macos::desktop_blur::DesktopBlurs;
#[cfg(target_os = "macos")]
use crate::system::macos::{self, floating};
use crate::viewport::Shown;
#[cfg(target_arch = "wasm32")]
use crate::web::reader::Adapter;
#[cfg(target_arch = "wasm32")]
use crate::web::typing;
#[cfg(target_arch = "wasm32")]
use crate::web::{SystemClipboard, canvas, hear_files, make_graphics, page};
use crate::{Clock, Frames, Request, Waker, Wakes, Window};

/// Reading one of more bytes than this could hold up a frame.
const LARGE_FILE: u64 = 256 * 1024;
const SHOT_FRAME: u32 = 30;
/// Between frames that are drawn without the GPU, on a display that doesn't say how often it shows one.
const USUAL_PACE: Duration = Duration::from_micros(16_667);
/// It looks how often the display shows a frame once in so many, as the window may be on another by then.
const LOOKS_AT_RATE: u32 = 64;
const WINDOW_NODE: u64 = 1;

pub struct Open {
    pub window: Shared,
    pub screen: Screen,
    pub access: Option<Access>,
}

impl Open {
    /// How many it's drawn with, or none while it's minimised.
    fn pixels(&self) -> Option<(u32, u32)> {
        let physical = pixels_of(&*self.window);
        let longest = match &self.screen {
            Screen::Gpu { renderer, .. } => renderer.device().limits().max_texture_dimension_2d,
            _ => u32::MAX,
        };
        let some = physical.width > 0 && physical.height > 0;
        some.then_some((physical.width.min(longest), physical.height.min(longest)))
    }
}

pub struct Access {
    pub adapter: Adapter,
    pub bridge: Bridge,
    pub listening: bool,
}

/// How long the system may take over a frame before it's taken not to be giving any.
pub const FRAME_PATIENCE: Duration = Duration::from_millis(250);

pub struct Pane<M: Clone + 'static> {
    pub name: String,
    pub settings: Window,
    pub ui: Ui<M>,
    pub on_close: Option<M>,
    pub asked: Vec<Request>,
    pub viewports: Vec<Shown>,
    #[cfg(any(target_os = "ios", target_os = "android"))]
    pub views: Views,
    pub open: Option<Open>,
    pub refused: bool,
    pub inner: (u32, u32),
    fitted: Option<Size>,
    pub pointer: Point,
    pub carrying: Option<Option<Point>>,
    /// Files were let go of over it, and which they are has yet to be told.
    pub dropping: Option<DataTransferId>,
    /// The fingers that are down.
    pub fingers: HashSet<u64>,
    /// A button of the mouse went down on it, and it hasn't come up.
    pub pressing: bool,
    /// The pointer goes to what's behind it for now.
    #[cfg(target_os = "macos")]
    pub let_through: bool,
    /// When the pointer was last found somewhere else on it, while it's looked for and not only heard of.
    #[cfg(target_os = "macos")]
    pub followed: Option<Instant>,
    #[cfg(target_os = "macos")]
    pub desktop_blurs: DesktopBlurs,
    #[cfg(target_os = "macos")]
    pub mac_views: MacViews,
    /// The system was told where what's typed goes.
    typing: bool,
    /// For one that leaves the focus, while there's something to type in or for Escape to close.
    #[cfg(target_os = "macos")]
    holds_keyboard: bool,
    cursor: Cursor,
    pub cursorless: bool,
    /// Where to save what the next frame shows.
    pub shot: Option<PathBuf>,
    pub resizing: bool,
    #[cfg(target_arch = "wasm32")]
    pub keep_typing_in_view: bool,
    pub focused: bool,
    /// Nothing of it can be seen, as the system has it.
    pub covered: bool,
    pub modifiers: Modifiers,
    pub last_frame: Instant,
    /// When the last frame was due, which the next is counted from.
    beat: Instant,
    steps: Steps,
    /// When a frame was asked for that hasn't come.
    pub asked_at: Option<Instant>,
    /// Something that isn't in the interface wants another frame.
    again: bool,
    pace: Duration,
    /// Frames in a row the GPU gave nothing to draw into.
    pub misses: u32,
    sought: HashSet<Arc<str>>,
    fetches: Option<(Handle<Fetched>, Receiver<Fetched>)>,
    /// How many pictures are on their way.
    fetching: usize,
    frames: u32,
}

/// A picture by its path, which may be tiled.
type Fetched = (Arc<str>, bool, Result<Pixmap, String>);

#[cfg(not(target_arch = "wasm32"))]
fn shown_size(width: f32, height: f32) -> Size {
    Size::new(width, height)
}

#[cfg(target_arch = "wasm32")]
fn shown_size(width: f32, height: f32) -> Size {
    page().map_or(Size::new(width, height), |page| Size::new(page.width.min(width), page.height.min(height)))
}

pub fn level(on_top: bool) -> WindowLevel {
    if on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }
}

fn placed(attributes: WindowAttributes, settings: &Window, display: Option<&MonitorHandle>) -> WindowAttributes {
    if let Some(corner) = settings.position {
        return attributes.with_position(LogicalPosition::new(corner.x, corner.y));
    }
    let Some(display) = display else { return attributes };
    let scale = display.scale_factor();
    let Some((corner, size)) = display.position().zip(display.current_video_mode().map(|mode| mode.size())) else {
        return attributes;
    };
    let own = LogicalSize::new(settings.width, settings.height).to_physical::<f64>(scale);
    let x = f64::from(corner.x) + (f64::from(size.width) - own.width) * 0.5;
    let y = f64::from(corner.y) + (f64::from(size.height) - own.height) * 0.5;
    if cfg!(target_os = "macos") {
        // winit would divide a physical place by the scale of a different display.
        attributes.with_position(LogicalPosition::new(x / scale, y / scale))
    } else {
        attributes.with_position(PhysicalPosition::new(x, y))
    }
}

impl Window {
    pub(crate) fn reveal(&self, window: &dyn WinitWindow, visible: bool) {
        #[cfg(target_os = "macos")]
        if visible && !self.takes_focus {
            return floating::show(window);
        }
        window.set_visible(visible);
    }

    /// An interface with what this says of how it works.
    pub(crate) fn shows<M: Clone + 'static>(&self, ui: Ui<M>) -> Ui<M> {
        let mut ui = ui.with_options(self.options);
        ui.set_hints(self.hints);
        ui.set_fills_edges(self.fills_edges);
        ui.set_scrollbars(self.scrollbars.then(Scrollbars::default));
        ui
    }
}

fn apart(most: u32) -> Duration {
    Duration::from_secs_f64(1.0 / f64::from(most.max(1)))
}

/// When the frame drawn `now` was due. Counting from when each is drawn would have every one a little later.
fn beat(last: Instant, now: Instant, apart: Duration) -> Instant {
    let due = last + apart;
    if due <= now && now.duration_since(due) < apart { due } else { now }
}

/// Has the letters that several keys make shown where they'll be, which on a phone is for its own field to do.
#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn tell_of_typing(window: &dyn WinitWindow, already: bool, place: ImeRequestData) {
    let request = if already {
        ImeRequest::Update(place)
    } else {
        let able = ImeCapabilities::new().with_cursor_area();
        let Some(request) = ImeEnableRequest::new(able, place) else { return };
        ImeRequest::Enable(request)
    };
    window.request_ime_update(request).ok();
}

#[cfg(any(target_os = "ios", target_os = "android"))]
fn tell_of_typing(window: &dyn WinitWindow, _already: bool, place: ImeRequestData) {
    window.request_ime_update(ImeRequest::Update(place)).ok();
}

/// A frame's own layer would be seen through the holes in it that are for views.
#[cfg(target_os = "macos")]
fn behind_frames(background: Color) -> Color {
    if names().is_some() { Color::TRANSPARENT } else { background }
}

impl<M: Clone + 'static> Pane<M> {
    pub fn new(name: &str, settings: Window, root: Element<M>, fonts: &Fonts) -> Pane<M> {
        let mut ui = settings.shows(Ui::new(size_of(&settings), root)).with_measure(fonts.clone());
        ui.set_platform(SystemClipboard);
        Pane::showing(name, settings, ui)
    }

    pub fn showing(name: &str, settings: Window, ui: Ui<M>) -> Pane<M> {
        Pane {
            name: name.to_owned(),
            settings,
            ui,
            on_close: None,
            asked: Vec::new(),
            viewports: Vec::new(),
            #[cfg(any(target_os = "ios", target_os = "android"))]
            views: Views::default(),
            open: None,
            inner: (0, 0),
            fitted: None,
            pointer: Point::ZERO,
            carrying: None,
            dropping: None,
            fingers: HashSet::new(),
            pressing: false,
            #[cfg(target_os = "macos")]
            let_through: false,
            #[cfg(target_os = "macos")]
            followed: None,
            #[cfg(target_os = "macos")]
            desktop_blurs: DesktopBlurs::default(),
            #[cfg(target_os = "macos")]
            mac_views: MacViews::default(),
            typing: false,
            #[cfg(target_os = "macos")]
            holds_keyboard: false,
            cursor: Cursor::Default,
            cursorless: false,
            shot: None,
            resizing: false,
            #[cfg(target_arch = "wasm32")]
            keep_typing_in_view: false,
            focused: false,
            covered: false,
            modifiers: Modifiers::NONE,
            last_frame: Instant::now(),
            beat: Instant::now(),
            steps: Steps::default(),
            asked_at: None,
            again: false,
            pace: USUAL_PACE,
            refused: false,
            misses: 0,
            sought: HashSet::new(),
            fetches: None,
            fetching: 0,
            frames: 0,
        }
    }

    /// Where in the interface something of the system's is.
    pub fn within(&self, position: PhysicalPosition<f64>) -> Point {
        let scale = self.scale();
        Point::new(position.x as f32 / scale, position.y as f32 / scale)
    }

    pub fn is(&self, id: WindowId) -> bool {
        self.open.as_ref().is_some_and(|open| open.window.id() == id)
    }

    /// Whether it's there to be seen, though others may be over it.
    pub fn is_out(&self) -> bool {
        self.open.as_ref().is_some_and(|Open { window, .. }| {
            window.is_visible() != Some(false) && window.is_minimized() != Some(true)
        })
    }

    /// Though nothing has changed in the interface.
    pub fn draw_another(&mut self) {
        self.again = true;
    }

    pub fn redraw(&self) {
        if let Some(open) = &self.open {
            draw_next(&*open.window);
        }
    }

    pub fn scale(&self) -> f32 {
        let Some(open) = &self.open else { return self.settings.scale.unwrap_or(1.0) };
        let logical = self.settings.scale.unwrap_or(open.window.scale_factor() as f32);
        let Some((width, height)) = open.pixels() else { return logical };
        logical * self.settings.zoom.at(Size::new(width as f32 / logical, height as f32 / logical))
    }

    /// How many of what the system counts in there are to a pixel of the interface.
    pub fn enlarged(&self) -> f32 {
        self.scale() / self.open.as_ref().map_or(1.0, |open| open.window.scale_factor() as f32)
    }

    /// What's being typed in, where the page has it.
    #[cfg(target_arch = "wasm32")]
    pub fn typing_in_page(&mut self) -> Option<Typing> {
        let typing = self.ui.typing()?;
        let (Rect { x, y, width, height }, larger) = (typing.area, self.enlarged());
        Some(Typing { area: Rect::new(x * larger, y * larger, width * larger, height * larger), ..typing })
    }

    pub fn show(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        proxy: &Proxy,
        #[cfg_attr(target_arch = "wasm32", expect(unused_variables))] graphics: &mut Option<Graphics>,
    ) -> Result<Shared, String> {
        self.fetches = Some(Handle::new(Some(Waker(Wakes::Window(proxy.clone())))));
        let settings = &self.settings;
        let display = settings.display.and_then(|id| find(event_loop, id));
        let mut attributes = WindowAttributes::default()
            .with_title(&settings.title)
            .with_surface_size(LogicalSize::new(settings.width, settings.height))
            .with_decorations(settings.decorated)
            .with_resizable(settings.resizable)
            .with_transparent(settings.transparent)
            .with_visible(settings.visible && !settings.accessible && !settings.cover)
            .with_window_level(level(settings.on_top));
        #[cfg(target_os = "macos")]
        if !settings.takes_focus {
            let own = WindowAttributesMacOS::default().with_panel(true).with_has_shadow(false);
            attributes = attributes.with_platform_attributes(Box::new(own)).with_visible(false);
        }
        #[cfg(windows)]
        {
            let own = WindowAttributesWindows::default().with_skip_taskbar(!settings.in_dock);
            attributes = attributes.with_platform_attributes(Box::new(own));
        }
        attributes = placed(attributes, settings, display.as_ref());
        #[cfg(target_arch = "wasm32")]
        {
            let canvas = canvas();
            if let Some(canvas) = canvas.as_ref().filter(|_| settings.page_typing) {
                typing::prepare(canvas);
            }
            if let Some(canvas) = &canvas {
                hear_files(canvas);
            }
            attributes =
                attributes.with_platform_attributes(Box::new(WindowAttributesWeb::default().with_canvas(canvas)));
            attributes.surface_size = None;
        }
        // It would be as large as this, and not as the screen.
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            attributes.surface_size = None;
        }
        let covered = settings.cover && !cfg!(target_os = "macos");
        let fullscreen = (settings.fullscreen || covered).then_some(Fullscreen::Borderless(display));
        if !settings.accessible {
            attributes = attributes.with_fullscreen(fullscreen.clone());
        }
        if let Some(icon) = &settings.icon {
            let picture = RgbaIcon::new(icon.rgba.clone(), icon.width, icon.height);
            attributes = attributes.with_window_icon(picture.ok().map(Into::into));
        }
        let window: Shared = Arc::from(event_loop.create_window(attributes).map_err(|why| why.to_string())?);
        #[cfg(target_os = "macos")]
        floating::settle(&*window, settings);
        // Screen readers have to be told of a window before it's first shown.
        let access = settings.accessible.then(|| {
            #[cfg(target_arch = "wasm32")]
            let adapter = Some(Adapter::new(window.id()));
            #[cfg(not(target_arch = "wasm32"))]
            let adapter = Adapter::new(event_loop, &*window, &Asks::new(window.id(), proxy.clone()));
            if !settings.cover {
                settings.reveal(&*window, settings.visible);
            }
            if fullscreen.is_some() {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                fill_screen(&*window, true);
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                window.set_fullscreen(fullscreen);
            }
            adapter.map(|adapter| Access { adapter, bridge: Bridge::new(WINDOW_NODE), listening: false })
        });
        let access = access.flatten();
        if !settings.accessible && !settings.takes_focus && !settings.cover {
            settings.reveal(&*window, settings.visible);
        }
        #[cfg(target_arch = "wasm32")]
        let screen = Screen::Waiting(make_graphics(window.clone(), proxy.clone()));
        #[cfg(not(target_arch = "wasm32"))]
        let screen = Self::screen(settings, &window, graphics)?;
        self.last_frame = Instant::now();
        self.open = Some(Open { window: window.clone(), screen, access });
        Ok(window)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn screen(settings: &Window, window: &Shared, graphics: &mut Option<Graphics>) -> Result<Screen, String> {
        // The system's own views are behind what's drawn, which has to let them through.
        #[cfg(target_os = "macos")]
        let transparent = settings.transparent || names().is_some();
        #[cfg(not(target_os = "macos"))]
        let transparent = settings.transparent;
        let gpu = if settings.software { None } else { gpu_screen(graphics, window, transparent) };
        #[cfg(target_os = "macos")]
        if gpu.is_some() {
            macos::keep_frames_unstretched(&**window, behind_frames(settings.background));
        }
        gpu.map_or_else(|| cpu_screen(window), Ok)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn let_go_of_gpu(&mut self) {
        if let Some(open) = &mut self.open {
            open.screen = Screen::Lost;
        }
        self.misses = 0;
        self.sought.clear();
        self.viewports.iter_mut().for_each(Shown::forget);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn draw_again_on(&mut self, graphics: &mut Option<Graphics>) {
        if let Some(open) = &mut self.open {
            open.screen = Self::screen(&self.settings, &open.window, graphics).unwrap_or_else(|why| {
                log::error!("{why}");
                Screen::Lost
            });
            draw_next(&*open.window);
        }
    }

    pub fn set_background(&mut self, background: Color) {
        self.settings.background = background;
        self.again = true;
        #[cfg(target_os = "macos")]
        if let Some(Open { window, screen: Screen::Gpu { .. }, .. }) = &self.open {
            macos::keep_frames_unstretched(&**window, behind_frames(background));
        }
        self.set_clock(self.settings.clock);
        self.redraw();
    }

    pub fn set_clock(&mut self, clock: Clock) {
        self.settings.clock = clock;
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if let Some(open) = &self.open {
            let behind = match clock {
                Clock::ByBackground => self.settings.background,
                Clock::Black => Color::WHITE,
                Clock::White => Color::BLACK,
            };
            show_clock_on(&*open.window, behind);
        }
    }

    pub fn announce(&mut self) {
        let scale = self.scale();
        let Some(open) = &mut self.open else { return };
        let Some(Access { adapter, bridge, .. }) = open.access.as_mut().filter(|access| access.listening) else {
            return;
        };
        let title = open.window.title();
        adapter.update_if_active(|| bridge.update(&mut self.ui, &title, scale));
        #[cfg(target_os = "ios")]
        reader::ask_again_about(bridge.renamed());
    }

    /// Pictures that are the first of their path come from `Window::assets` at once, or with the next frames if they're large
    /// or from what's shipped.
    fn supply_pictures(&mut self, commands: &[DrawCommand]) {
        #[cfg(target_arch = "wasm32")]
        if self.open.as_ref().is_none_or(|open| matches!(open.screen, Screen::Waiting(_))) {
            return;
        }
        let Some((handle, _)) = &self.fetches else { return };
        let mut found = Vec::new();
        for command in commands {
            let DrawCommand::Image { source, .. } = command else { continue };
            let (path, tiled) = match source {
                ImageSource::Asset { path, .. } => (path, false),
                ImageSource::Tiled { path, .. } => (path, true),
                _ => continue,
            };
            if !self.sought.insert(path.clone()) {
                continue;
            }
            let path = path.clone();
            if let Some(folder) = &self.settings.assets {
                let file = folder.join(&*path);
                let allowed = check(&path).map_err(|why| why.to_string());
                if allowed.is_ok() && file.metadata().is_ok_and(|file| file.len() > LARGE_FILE) {
                    self.fetching += 1;
                    handle.work(move || (path, tiled, Pixmap::load(file).map_err(|why| why.to_string())));
                    continue;
                }
                let picture = allowed.and_then(|()| Pixmap::load(file).map_err(|why| why.to_string()));
                found.push((path, tiled, picture));
            } else {
                self.fetching += 1;
                handle.load(&path.clone(), move |got| {
                    let picture = got
                        .map_err(|why| why.to_string())
                        .and_then(|bytes| Pixmap::decode(&bytes).map_err(|why| why.to_string()));
                    (path, tiled, picture)
                });
            }
        }
        for (path, tiled, picture) in found {
            self.supply(path, tiled, picture);
        }
    }

    /// Has the pictures that came since it last asked drawn.
    pub fn take_fetched(&mut self) {
        while self.fetching > 0
            && let Some((path, tiled, picture)) = self.fetches.as_ref().and_then(|(_, came)| came.try_recv().ok())
        {
            self.fetching -= 1;
            self.supply(path, tiled, picture);
            self.again = true;
        }
    }

    fn supply(&mut self, path: Arc<str>, tiled: bool, picture: Result<Pixmap, String>) {
        let Some(open) = &mut self.open else { return };
        let picture = match picture {
            Ok(picture) => picture,
            Err(why) => {
                log::error!("the picture {path:?} can't be shown: {why}");
                return;
            }
        };
        match &mut open.screen {
            Screen::Gpu { renderer, .. } => {
                if tiled {
                    renderer.set_picture(Picture::Tiled(path), &picture);
                } else if picture.width <= PACKED_LIMIT && picture.height <= PACKED_LIMIT {
                    renderer.pack(path, picture);
                } else {
                    renderer.set_picture(Picture::Asset(path), &picture);
                }
            }
            #[cfg(target_arch = "wasm32")]
            Screen::Waiting(_) => {}
            #[cfg(not(target_arch = "wasm32"))]
            Screen::Lost => {}
            Screen::Cpu { textures, .. } => {
                textures.insert(ImageId::asset(&path), picture);
            }
        }
    }

    /// How long until it can draw what has changed. None if nothing has. A screen drawn to by the GPU makes it wait by
    /// itself, and one that isn't would be drawn to thousands of times a second.
    pub fn draws_in(&mut self, now: Instant) -> Option<Duration> {
        let shown = self.open.as_ref().is_some_and(|open| {
            let size = pixels_of(&*open.window);
            size.width > 0 && size.height > 0
        });
        if !shown || !(self.again || self.ui.needs_frame()) {
            return None;
        }
        let paced = self.open.as_ref().is_some_and(|open| matches!(open.screen, Screen::Cpu { .. }));
        let least = match self.settings.frames {
            Frames::AtMost(most) => apart(most),
            _ if paced => self.pace,
            _ => return Some(Duration::ZERO),
        };
        Some(least.saturating_sub(now.duration_since(self.beat)))
    }

    pub fn due_in(&mut self, now: Instant) -> Option<Duration> {
        self.open.as_ref()?;
        let due = Duration::try_from_secs_f32(self.ui.next_timer()?).ok()?;
        let wait = due.saturating_sub(now.duration_since(self.last_frame));
        let patience = self.asked_at.map(|asked| FRAME_PATIENCE.saturating_sub(now.duration_since(asked)));
        Some(wait.max(patience.unwrap_or_default()))
    }

    /// The seconds the interface has yet to be told of. Longer than a frame should take, and the rest was spent idle.
    pub fn catch_up(&mut self, now: Instant) -> f32 {
        let elapsed = now.duration_since(self.last_frame).as_secs_f32();
        let seconds = elapsed.min(0.1);
        self.last_frame = now;
        self.beat = match self.settings.frames {
            Frames::AtMost(most) => beat(self.beat, now, apart(most)),
            _ => now,
        };
        self.ui.idle(elapsed - seconds);
        self.steps.even(seconds)
    }

    /// How large the interface is to be drawn, if that isn't how large it is or was first drawn.
    pub fn fit(&mut self) -> Option<Size> {
        let (width, height) = self.open.as_ref()?.pixels()?;
        let scale = self.scale();
        self.ui.resize(shown_size(width as f32 / scale, height as f32 / scale));
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.keep_clear();
        let size = self.ui.room().size();
        (self.fitted.replace(size) != Some(size)).then_some(size)
    }

    /// Keeps the interface from under what the system shows over it.
    #[cfg(any(target_os = "ios", target_os = "android"))]
    pub fn keep_clear(&mut self) {
        let Some(open) = &self.open else { return };
        let (edges, scale) = (safe_area(&*open.window), self.scale());
        self.ui.set_safe_area(Insets {
            top: edges.top / scale,
            right: edges.right / scale,
            bottom: edges.bottom / scale,
            left: edges.left / scale,
        });
        let place = |rect: Rect| Rect::new(rect.x / scale, rect.y / scale, rect.width / scale, rect.height / scale);
        self.ui.set_covered(covered(&*open.window).into_iter().map(place).collect());
        self.ui.set_keyboard(keyboard(&*open.window) / scale);
    }

    pub fn draw(&mut self, fonts: &Fonts, now: Instant, seconds: f32, always: bool) {
        #[cfg(target_arch = "wasm32")]
        if !self.open.as_mut().is_some_and(|open| open.screen.settle(&open.window, self.settings.transparent)) {
            return;
        }
        let scale = self.scale();
        let Some(open) = &self.open else { return };
        let physical = pixels_of(&*open.window);
        let Some((width, height)) = open.pixels() else {
            // Minimized. Its layout is left as it was, or everything would move to fit nothing.
            self.ui.display_list();
            return;
        };
        self.inner = (physical.width, physical.height);
        self.ui.resize(shown_size(width as f32 / scale, height as f32 / scale));
        self.ui.set_pixel_snap(Some(scale));
        #[cfg(target_arch = "wasm32")]
        if std::mem::take(&mut self.keep_typing_in_view)
            && let Some(field) = self.ui.typing()
        {
            self.ui.scroll_into_view(field.id);
        }
        #[cfg(target_os = "macos")]
        if let Some(names) = names() {
            let shows = matches!(open.screen, Screen::Gpu { .. });
            self.ui.set_natives(if shows { Natives::Named(names) } else { Natives::None });
            if !shows {
                self.mac_views.clear();
            }
        }
        let commands = self.ui.display_list();
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            let (views, focused) = (self.ui.native_views(), self.ui.focused());
            let larger = self.enlarged();
            self.views.arrange(&views, focused, if cfg!(target_os = "ios") { larger } else { scale });
        }
        self.supply_pictures(&commands);
        let wanted = self.ui.cursor();
        #[cfg(target_arch = "wasm32")]
        {
            let typing = self.typing_in_page();
            typing::follow(typing, false);
        }
        #[cfg(target_os = "android")]
        {
            // Kotlin knows whether that has a use for the keyboard, and puts it away if not.
            let native = self.ui.focused().is_some_and(|id| self.ui.is_native(id));
            android::follow(self.ui.typing(), native);
        }
        #[cfg(target_os = "ios")]
        let typing = self.ui.typing();
        let caret = self.ui.caret_area();
        #[cfg(target_os = "macos")]
        let blurs = self.ui.desktop_blurs();
        #[cfg(target_os = "macos")]
        let (natives, focused, larger) = (self.ui.native_views(), self.ui.focused(), self.enlarged());
        let Some(open) = &mut self.open else { return };
        #[cfg(target_os = "ios")]
        ios::follow(&*open.window, typing);
        if !std::mem::take(&mut self.resizing) {
            if wanted != self.cursor {
                self.cursor = wanted;
                open.window.set_cursor(WindowCursor::Icon(cursor_icon(wanted)));
            }
            open.window.set_cursor_visible(!self.cursorless);
        }
        let typing = std::mem::replace(&mut self.typing, caret.is_some());
        if let Some(caret) = caret {
            let corner = PhysicalPosition::new(caret.x * scale, caret.y * scale);
            let size = PhysicalSize::new(caret.width * scale, caret.height * scale);
            let place = ImeRequestData::default().with_cursor_area(corner.into(), size.into());
            tell_of_typing(&*open.window, typing, place);
        } else if typing {
            open.window.request_ime_update(ImeRequest::Disable).ok();
        }
        #[cfg(target_os = "macos")]
        if !self.settings.takes_focus {
            let wants = self.typing || self.ui.is_open();
            match (std::mem::replace(&mut self.holds_keyboard, wants), wants) {
                (false, true) => floating::take_keyboard(&*open.window),
                (true, false) => floating::return_keyboard(&*open.window),
                _ => {}
            }
        }
        let listed = Instant::now();
        // `GUIPUI_SHOT=<png>` saves what the window shows once it has settled.
        self.frames += 1;
        let wanted_shot = std::env::var_os("GUIPUI_SHOT").filter(|_| self.name.is_empty() && self.frames <= SHOT_FRAME);
        let shooting = wanted_shot.is_some();
        let shot = wanted_shot.filter(|_| self.frames == SHOT_FRAME).map(PathBuf::from).or_else(|| self.shot.take());
        let mut moving = false;
        match &mut open.screen {
            Screen::Gpu { surface, config, renderer } => {
                // A live resize can grow the window between resize events, and the system stretches a surface of the old size.
                if (config.width, config.height) != (width, height) {
                    (config.width, config.height) = (width, height);
                    surface.configure(renderer.device(), config);
                }
                let waiting = profile::time(Phase::Wait, "screen");
                let wanted = present_mode(self.settings.frames);
                if config.present_mode != wanted {
                    config.present_mode = wanted;
                    surface.configure(renderer.device(), config);
                }
                #[cfg(target_os = "macos")]
                let together = {
                    let window = &*open.window;
                    let clear = self.settings.transparent;
                    let behind = if clear { Color::TRANSPARENT } else { self.settings.background };
                    self.mac_views.arrange(window, &natives, focused, (larger, behind));
                    self.desktop_blurs.show(window, &blurs, self.mac_views.lowest(), larger);
                    !self.desktop_blurs.is_empty() || !self.mac_views.is_empty()
                };
                #[cfg(target_os = "ios")]
                let together = ios::has_views();
                #[cfg(not(any(target_os = "macos", target_os = "ios")))]
                let together = false;
                let frame = match Frame::next(surface, (&*open.window, config, renderer.device()), together) {
                    Ok(frame) => {
                        self.misses = 0;
                        frame
                    }
                    Err(why) => {
                        self.misses += u32::from(why != wgpu::SurfaceError::Timeout);
                        surface.configure(renderer.device(), config);
                        draw_next(&*open.window);
                        return;
                    }
                };
                drop(waiting);
                let drawing = profile::time(Phase::Draw, "draw");
                let view = frame.texture().create_view(&wgpu::TextureViewDescriptor {
                    format: Some(view_format(config)),
                    ..Default::default()
                });
                for shown in &mut self.viewports {
                    moving |= shown.draw(renderer, &commands, scale, seconds);
                }
                moving |= renderer.draw_brought(&commands, scale, seconds);
                let clear = Some(self.settings.background);
                renderer.draw(&view, &Drawing { commands: &commands, fonts, width, height, scale, clear });
                drop(drawing);
                let waiting = profile::time(Phase::Wait, "show");
                open.window.pre_present_notify();
                frame.present(renderer.queue());
                drop(waiting);
                if let Some(path) = shot {
                    let mut picture = renderer.draw_to_pixmap(&commands, fonts, width, height, scale);
                    picture.premultiplied = true;
                    picture.save_png(path).ok();
                }
            }
            #[cfg(target_arch = "wasm32")]
            Screen::Waiting(_) => {}
            #[cfg(not(target_arch = "wasm32"))]
            Screen::Lost => {}
            Screen::Cpu { surface, picture, textures } => {
                if self.frames % LOOKS_AT_RATE == 1 {
                    let rate = open
                        .window
                        .current_monitor()
                        .and_then(|display| display.current_video_mode()?.refresh_rate_millihertz());
                    self.pace = rate
                        .map_or(USUAL_PACE, |rate| Duration::from_secs_f64(1000.0 / f64::from(rate.get().max(1000))));
                }
                self.ui.set_shades(false);
                if (picture.width, picture.height) != (width, height) {
                    *picture = Pixmap::new(width, height);
                }
                let behind = self.settings.background;
                let behind =
                    [behind.red, behind.green, behind.blue, 1.0].map(|channel| (channel * 255.0).round() as u8);
                picture.data.as_chunks_mut::<4>().0.fill(behind);
                let drawing = profile::time(Phase::Draw, "draw");
                rasterize_over(&commands, picture, scale, fonts, textures);
                drop(drawing);
                let drawn = Instant::now();
                present(surface, picture);
                if log::log_enabled!(log::Level::Debug) {
                    let (drawing, showing) = (drawn.duration_since(listed), drawn.elapsed());
                    log::debug!(
                        "frame: list {:.2} ms, draw {:.2} ms, show {:.2} ms",
                        listed.duration_since(now).as_secs_f32() * 1000.0,
                        drawing.as_secs_f32() * 1000.0,
                        showing.as_secs_f32() * 1000.0
                    );
                }
                if let Some(path) = shot {
                    picture.save_png(path).ok();
                }
            }
        }
        profile::end_frame();
        self.again = always || moving || shooting;
        if self.draws_in(Instant::now()).is_some_and(|wait| wait.is_zero()) {
            self.redraw();
        }
        self.announce();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use guipui::geometry::Size;

    use crate::Zoom;
    use crate::pane::{apart, beat};

    #[test]
    fn an_interface_is_as_large_as_its_window_lets_it_be() {
        let zoom = Zoom { designed_for: Some(Size::new(1280.0, 800.0)), least: 0.6, ..Zoom::default() };
        assert_eq!(zoom.at(Size::new(2560.0, 1600.0)), 2.0);
        assert_eq!(zoom.at(Size::new(2560.0, 800.0)), 1.0, "what it has least room for counts");
        assert_eq!(zoom.at(Size::new(320.0, 200.0)), 0.6);
        assert_eq!(Zoom { by: 1.5, ..Zoom::default() }.at(Size::new(320.0, 200.0)), 1.5);
    }

    #[test]
    fn frames_that_come_late_are_no_fewer() {
        let started = Instant::now();
        let (mut last, mut drawn) = (started, 0);
        let screen = Duration::from_micros(6_944);
        for refresh in 1..=1_440 {
            let now = started + screen * refresh;
            if now.duration_since(last) >= apart(60) {
                last = beat(last, now, apart(60));
                drawn += 1;
            }
        }
        assert!((598..=601).contains(&drawn), "{drawn} in ten seconds");
        let later = last + Duration::from_secs(5);
        assert_eq!(beat(last, later, apart(60)), later, "nothing is made up for after a rest");
    }
}
