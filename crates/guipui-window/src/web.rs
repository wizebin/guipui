pub(crate) mod address;
pub(crate) mod reader;
pub(crate) mod typing;

use std::cell::{Cell, RefCell};
use std::panic;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use guipui::file::File;
use guipui::geometry::{Point, Size};
use guipui::platform::{MemoryClipboard, Platform, Preferences};
use js_sys::{Error, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    ClipboardEvent, Document, DragEvent, Element, Event, EventTarget, FileList, HtmlCanvasElement, KeyboardEvent,
    MediaQueryList, PointerEvent, Response,
};
use winit::event_loop::EventLoopProxy;

use crate::screen::{Graphics, Shared, draw_next, first};
use crate::system::carry::{Carried, takes};
use crate::{Showing, Wake};

/// The latin, greek and cyrillic of Inter, which a page gets when `Window::fonts` is empty: it can't read the
/// system's. Give it along with others to keep it as the usual font.
pub const INTER: &[u8] = include_bytes!("../fonts/Inter.ttf");
const CANVAS: &str = "guipui";
const PAGE: &str = "guipui-page";
const FILL: &str = "position: fixed; top: 0; left: 0; width: 100vw; height: 100dvh; overflow: hidden;";

pub(crate) type Made = Option<(Graphics, wgpu::Surface<'static>)>;
pub(crate) type Making = Rc<RefCell<Option<Made>>>;

pub(crate) fn document() -> Option<Document> {
    web_sys::window()?.document()
}

/// Asked before whatever only some browsers have. Calling what isn't there stops the page for good.
pub(crate) fn has(on: &JsValue, name: &str) -> bool {
    Reflect::has(on, &name.into()).unwrap_or(false)
}

pub(crate) fn canvas() -> Option<HtmlCanvasElement> {
    let document = document()?;
    if let Some(own) = document.get_element_by_id(CANVAS) {
        return own.dyn_into().ok();
    }
    let page = document.create_element("div").ok()?;
    page.set_id(PAGE);
    page.set_attribute("style", FILL).ok()?;
    document.body()?.append_child(&page).ok()?;
    let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_id(CANVAS);
    page.append_child(&canvas).ok()?;
    reach(&page, &canvas);
    Some(canvas)
}

pub(crate) fn go(address: &str) {
    if let Some(window) = web_sys::window() {
        window.location().assign(address).ok();
    }
}

/// A file that's served along with the page.
pub(crate) async fn fetched(address: &str) -> Result<Vec<u8>, String> {
    let window = web_sys::window().ok_or("there's no page")?;
    let said = |why: JsValue| why.dyn_ref::<Error>().map_or_else(String::new, |why| why.message().into());
    let response = JsFuture::from(window.fetch_with_str(address)).await.map_err(said)?;
    let response: Response = response.dyn_into().map_err(said)?;
    if !response.ok() {
        return Err(format!("the server said {}", response.status()));
    }
    let held = JsFuture::from(response.array_buffer().map_err(said)?).await.map_err(said)?;
    Ok(Uint8Array::new(&held).to_vec())
}

/// Once the page has had time to draw, and no sooner than this.
pub(crate) fn later(wait: Duration, work: impl FnOnce() + 'static) {
    let work = Closure::once_into_js(work);
    if let Some(window) = web_sys::window() {
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(work.unchecked_ref(), wait.as_millis() as i32)
            .ok();
    }
}

/// The rest of a page the canvas is put in keeps its own keys and pasting.
fn is_ours(element: &Element) -> bool {
    element.id().starts_with(CANVAS)
}

fn takes_paste() -> bool {
    let Some(focused) = document().and_then(|document| document.active_element()) else { return true };
    is_ours(&focused) || (page_element().is_some() && focused.tag_name() == "BODY")
}

fn page_element() -> Option<Element> {
    document()?.get_element_by_id(PAGE)
}

pub(crate) fn page() -> Option<Size> {
    page_element().map(|page| Size::new(page.client_width() as f32, page.client_height() as f32))
}

/// Makes the canvas as large as the screen, however little of it the page shows. Resized along with the page, a
/// browser stretches the last picture to the new size until the next is ready.
fn reach(page: &Element, canvas: &HtmlCanvasElement) {
    let screen = web_sys::window().and_then(|window| window.screen().ok());
    let across = screen.as_ref().and_then(|screen| screen.width().ok()).unwrap_or(0);
    let down = screen.as_ref().and_then(|screen| screen.height().ok()).unwrap_or(0);
    let width = across.max(page.client_width()).max(canvas.client_width());
    let height = down.max(page.client_height()).max(canvas.client_height());
    if (width, height) != (canvas.client_width(), canvas.client_height()) {
        let style = format!("display: block; outline: none; width: {width}px; height: {height}px;");
        canvas.set_attribute("style", &style).ok();
    }
}

pub(crate) fn name_page(title: &str) {
    if let Some(document) = document() {
        document.set_title(title);
    }
}

pub(crate) fn page_showing() -> Showing {
    document()
        .map_or(Showing::AT_FIRST, |page| Showing { seen: !page.hidden(), focused: page.has_focus().unwrap_or(false) })
}

fn page_resized() {
    let Some(page) = page_element() else { return };
    let seen = web_sys::window().and_then(|window| window.visual_viewport()).filter(|seen| seen.scale() == 1.0);
    if let Some(seen) = seen {
        let place = format!("{FILL} height: {}px; top: {}px;", seen.height(), seen.offset_top());
        page.set_attribute("style", &place).ok();
    }
    let canvas = page.first_element_child().and_then(|canvas| canvas.dyn_into().ok());
    if let Some(canvas) = canvas {
        reach(&page, &canvas);
    }
    wake(Wake::Resized);
}

/// Those that can't be read, as folders can't, are left out. They're asked for before it returns, as a drop's list may
/// not last.
pub(crate) fn read_files(files: Option<FileList>) -> impl Future<Output = Vec<File>> {
    let count = files.as_ref().map_or(0, FileList::length);
    let asked: Vec<_> = (0..count)
        .filter_map(|place| files.as_ref()?.get(place))
        .map(|file| (file.name(), JsFuture::from(file.array_buffer())))
        .collect();
    async move {
        let mut read = Vec::new();
        for (name, contents) in asked {
            if let Ok(contents) = contents.await {
                read.push(File::held(name, Uint8Array::new(&contents).to_vec()));
            }
        }
        read
    }
}

pub(crate) fn hear_files(canvas: &HtmlCanvasElement) {
    let carries = |event: &DragEvent| {
        let kinds = event.data_transfer().map(|data| data.types());
        kinds.is_some_and(|kinds| kinds.iter().any(|kind| kind == "Files"))
    };
    for name in ["dragenter", "dragover"] {
        let shown = canvas.clone();
        hear(Some(canvas.clone()), name, false, move |event: DragEvent| {
            if !carries(&event) {
                return;
            }
            event.prevent_default();
            if let Some(data) = event.data_transfer() {
                data.set_drop_effect(if takes() { "copy" } else { "none" });
            }
            let corner = shown.get_bounding_client_rect();
            let position =
                Point::new(event.client_x() as f32 - corner.x() as f32, event.client_y() as f32 - corner.y() as f32);
            wake(Wake::Carried(Carried::Over { surface: 0, position }));
        });
    }
    hear(Some(canvas.clone()), "dragleave", false, |_: DragEvent| wake(Wake::Carried(Carried::Left)));
    hear(Some(canvas.clone()), "drop", false, move |event: DragEvent| {
        if !carries(&event) {
            return;
        }
        event.prevent_default();
        let files = read_files(event.data_transfer().and_then(|data| data.files()));
        spawn_local(async move {
            let files = files.await;
            wake(Wake::Carried(if files.is_empty() { Carried::Left } else { Carried::Dropped(files) }));
        });
    });
}

thread_local! {
    static PEN: Cell<Option<f32>> = const { Cell::new(None) };
}

fn asks_for(query: &str) -> Option<MediaQueryList> {
    web_sys::window()?.match_media(query).ok().flatten()
}

const DARK: &str = "(prefers-color-scheme: dark)";
const LESS_MOTION: &str = "(prefers-reduced-motion: reduce)";
const MORE_CONTRAST: &str = "(prefers-contrast: more)";

pub(crate) fn preferences() -> Preferences {
    let asked = |query: &str| asks_for(query).map(|answer| answer.matches());
    Preferences {
        dark: asked(DARK),
        less_motion: asked(LESS_MOTION).unwrap_or_default(),
        more_contrast: asked(MORE_CONTRAST).unwrap_or_default(),
        double_click: None,
    }
}

/// The lists are kept, since one that's let go of says nothing.
fn hear_preferences() {
    thread_local!(static ASKED: RefCell<Vec<MediaQueryList>> = const { RefCell::new(Vec::new()) });
    for query in [DARK, LESS_MOTION, MORE_CONTRAST] {
        let Some(list) = asks_for(query) else { continue };
        hear(Some(list.clone()), "change", false, |_: Event| wake(Wake::Preferences));
        ASKED.with_borrow_mut(|asked| asked.push(list));
    }
}

pub(crate) fn pen_pressure() -> Option<f32> {
    PEN.get()
}

/// Hears of each pointer before winit does, which takes a pen for a mouse.
fn hear_pens() {
    for name in ["pointerdown", "pointermove", "pointerup"] {
        hear(web_sys::window(), name, true, |event: PointerEvent| {
            PEN.set((event.pointer_type() == "pen").then(|| event.pressure()));
        });
    }
}

pub(crate) fn make_graphics(window: Shared, proxy: EventLoopProxy<Wake>) -> Making {
    let making = Making::default();
    let made = making.clone();
    spawn_local(async move {
        let graphics = first(&window).await;
        *made.borrow_mut() = Some(graphics);
        proxy.send_event(Wake::Look).ok();
        draw_next(&window);
    });
    making
}

/// winit keeps every key from the browser, and these are the browser's own, or how it knows to paste.
pub(crate) fn is_browsers(event: &KeyboardEvent) -> bool {
    let key = event.key().to_lowercase();
    let command = event.ctrl_key() || event.meta_key();
    if !command {
        return matches!(key.as_str(), "f5" | "f11");
    }
    let tools = event.shift_key() || event.alt_key();
    match key.as_str() {
        "l" => !event.shift_key(),
        "v" | "r" | "t" | "n" | "w" => true,
        "i" | "j" | "c" => tools,
        _ => false,
    }
}

pub(crate) fn hear<E: JsCast + 'static>(
    on: Option<impl AsRef<EventTarget>>,
    name: &str,
    early: bool,
    mut heard: impl FnMut(E) + 'static,
) {
    let Some(on) = on else { return };
    let listener = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        if let Ok(event) = event.dyn_into() {
            heard(event);
        }
    });
    let function = listener.as_ref().unchecked_ref();
    on.as_ref().add_event_listener_with_callback_and_bool(name, function, early).ok();
    listener.forget();
}

fn held() -> &'static MemoryClipboard {
    static HELD: OnceLock<MemoryClipboard> = OnceLock::new();
    HELD.get_or_init(MemoryClipboard::default)
}

fn pasted(event: &ClipboardEvent) -> Option<()> {
    let data = event.clipboard_data()?;
    let text = data.get_data("text/plain").unwrap_or_default();
    if held().contents().as_ref() != Some(&text) {
        let kinds = data.types();
        let named = kinds.iter().filter_map(|kind| kind.as_string()).filter(|kind| kind.contains('/'));
        let kinds: Vec<(String, String)> =
            named.filter_map(|kind| Some((kind.clone(), data.get_data(&kind).ok()?))).collect();
        let kinds: Vec<(&str, &[u8])> = kinds.iter().map(|(kind, words)| (kind.as_str(), words.as_bytes())).collect();
        held().clone().write_kinds(&text, &kinds);
    }
    Some(())
}

thread_local! {
    static PROXY: RefCell<Option<EventLoopProxy<Wake>>> = const { RefCell::new(None) };
}

pub(crate) fn wake(wake: Wake) {
    PROXY.with_borrow(|proxy| proxy.as_ref().map(|proxy| proxy.send_event(wake).ok()));
}

pub(crate) fn prepare(proxy: EventLoopProxy<Wake>, hash_links: bool) {
    address::hear_links(hash_links);
    // A page shows nothing of a panic otherwise.
    panic::set_hook(Box::new(|about| {
        let told = Error::new(&about.to_string());
        let stack = Reflect::get(&told, &"stack".into()).ok().and_then(|stack| stack.as_string()).unwrap_or_default();
        web_sys::console::error_1(&format!("{about}\n{stack}").into());
    }));
    PROXY.set(Some(proxy));
    hear_pens();
    hear_preferences();
    hear(document(), "keydown", true, |event: KeyboardEvent| {
        let within = event.target().and_then(|target| target.dyn_into().ok());
        if is_browsers(&event) && within.is_some_and(|within| is_ours(&within)) {
            event.stop_immediate_propagation();
        }
    });
    hear(web_sys::window(), "resize", false, |_: Event| page_resized());
    hear(web_sys::window(), "blur", false, |_: Event| wake(Wake::LetGo));
    hear(web_sys::window(), "focus", false, |_: Event| wake(Wake::Look));
    hear(document(), "visibilitychange", false, |_: Event| wake(Wake::Look));
    hear(document(), "pointerlockchange", false, |_: Event| {
        wake(Wake::PointerHeld(document().is_some_and(|document| document.pointer_lock_element().is_some())));
    });
    // On a Mac, keys let go of while Command is held are never told of.
    hear(document(), "keyup", true, |event: KeyboardEvent| {
        if event.key() == "Meta" {
            wake(Wake::LetGo);
        }
    });
    let seen = web_sys::window().and_then(|window| window.visual_viewport());
    for name in ["resize", "scroll"] {
        hear(seen.clone(), name, false, |_: Event| page_resized());
    }
    hear(document(), "paste", false, |event: ClipboardEvent| {
        if takes_paste() && pasted(&event).is_some() {
            event.prevent_default();
            wake(Wake::Pasted);
        }
    });
}

/// A page may write to the clipboard as a key or button is pressed. It reads it when the person pastes, or by asking,
/// which the browser may have them confirm.
pub(crate) struct SystemClipboard;

impl Platform for SystemClipboard {
    fn read_clipboard(&mut self) -> Option<String> {
        held().contents()
    }

    fn ask_to_paste(&mut self) -> bool {
        let Some(window) = web_sys::window().filter(web_sys::Window::is_secure_context) else { return false };
        let clipboard = window.navigator().clipboard();
        if !has(&clipboard, "readText") {
            return false;
        }
        let asked = clipboard.read_text();
        spawn_local(async move {
            let Some(text) = JsFuture::from(asked).await.ok().and_then(|text| text.as_string()) else { return };
            if held().contents().as_ref() != Some(&text) {
                held().clone().write_clipboard(&text);
            }
            wake(Wake::Pasted);
        });
        true
    }

    fn write_clipboard(&mut self, text: &str) {
        self.write_kinds(text, &[]);
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn read_kind(&mut self, kind: &str) -> Option<Vec<u8>> {
        held().clone().read_kind(kind)
    }

    fn write_kinds(&mut self, text: &str, kinds: &[(&str, &[u8])]) {
        held().clone().write_kinds(text, kinds);
        if let Some(window) = web_sys::window().filter(web_sys::Window::is_secure_context) {
            let _ = window.navigator().clipboard().write_text(text);
        }
    }
}
