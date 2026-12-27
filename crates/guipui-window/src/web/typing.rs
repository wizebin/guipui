//! Typing in a browser. A page is only given a phone's keyboard, corrections and composed letters in a text field of
//! its own, so an unseen one follows whichever of ours has the focus, and what's done to it is done to ours.

use std::cell::{Cell, RefCell};

use guipui::id::NodeId;
use guipui::ui::edit::Typing;
use js_sys::{Function, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    CompositionEvent, Document, Element, Event, FocusOptions, HtmlCanvasElement, HtmlElement, HtmlInputElement,
    HtmlTextAreaElement, KeyboardEvent, KeyboardEventInit,
};

use crate::Wake;
use crate::web::reader::holds_focus;
use crate::web::{canvas, document, hear, is_browsers, wake};

/// Any smaller and a phone zooms in on it.
const LOOK: &str = "position: fixed; margin: 0; padding: 0; border: 0; outline: 0; resize: none; overflow: hidden; \
                    opacity: 0; pointer-events: none; font-size: 16px; white-space: pre;";

const PLAIN: &str = "guipui-typing";
const SECRET: &str = "guipui-typing-secret";

/// One of the page's own fields. A password goes in one meant for it, or a phone's keyboard learns it and a screen
/// reader says it.
#[derive(Clone)]
enum Area {
    Plain(HtmlTextAreaElement),
    Secret(HtmlInputElement),
}

impl Area {
    fn made(document: &Document, secret: bool) -> Option<Area> {
        let element = document.create_element(if secret { "input" } else { "textarea" }).ok()?;
        element.set_id(if secret { SECRET } else { PLAIN });
        element.set_attribute("style", LOOK).ok()?;
        element.set_attribute("aria-hidden", "true").ok()?;
        element.set_attribute("tabindex", "-1").ok()?;
        element.set_attribute("autocomplete", if secret { "new-password" } else { "off" }).ok()?;
        element.set_attribute("spellcheck", "false").ok()?;
        if secret {
            element.set_attribute("type", "password").ok()?;
        }
        document.body()?.append_child(&element).ok()?;
        match secret {
            true => element.dyn_into().ok().map(Area::Secret),
            false => element.dyn_into().ok().map(Area::Plain),
        }
    }

    fn element(&self) -> &HtmlElement {
        match self {
            Area::Plain(area) => area,
            Area::Secret(area) => area,
        }
    }

    fn value(&self) -> String {
        match self {
            Area::Plain(area) => area.value(),
            Area::Secret(area) => area.value(),
        }
    }

    fn set_value(&self, value: &str) {
        match self {
            Area::Plain(area) => area.set_value(value),
            Area::Secret(area) => area.set_value(value),
        }
    }

    fn selected(&self) -> (u32, u32) {
        let (start, end) = match self {
            Area::Plain(area) => (area.selection_start(), area.selection_end()),
            Area::Secret(area) => (area.selection_start(), area.selection_end()),
        };
        let place = |place: Result<Option<u32>, _>| place.ok().flatten().unwrap_or(0);
        (place(start), place(end))
    }

    fn select(&self, start: u32, end: u32) {
        match self {
            Area::Plain(area) => area.set_selection_range(start, end).ok(),
            Area::Secret(area) => area.set_selection_range(start, end).ok(),
        };
    }
}

struct Field {
    area: Area,
    /// The other one, for when what's typed turns secret or stops being.
    other: Area,
    canvas: HtmlCanvasElement,
    following: Option<NodeId>,
    placed: String,
    agreed: (String, u32, u32),
    composing: bool,
    several: bool,
    /// A phone only shows its keyboard for a field given the focus as a finger lifts.
    waits_for_lift: bool,
}

thread_local! {
    static FIELD: RefCell<Option<Field>> = const { RefCell::new(None) };
}

fn with<Answer>(ask: impl FnOnce(&mut Field) -> Answer) -> Option<Answer> {
    FIELD.with(|field| field.try_borrow_mut().ok()?.as_mut().map(ask))
}

/// A page counts in UTF-16.
fn units(text: &str, bytes: usize) -> u32 {
    text.get(..bytes).unwrap_or(text).encode_utf16().count() as u32
}

fn bytes(text: &str, units: u32) -> usize {
    let mut left = units as usize;
    for (at, letter) in text.char_indices() {
        if left == 0 {
            return at;
        }
        left = left.saturating_sub(letter.len_utf16());
    }
    text.len()
}

fn is_composing(event: &KeyboardEvent) -> bool {
    event.is_composing() || matches!(event.key().as_str(), "Dead" | "Process" | "Unidentified" | "Compose")
}

fn is_typing(event: &KeyboardEvent) -> bool {
    let command = (event.ctrl_key() || event.meta_key()) && !event.get_modifier_state("AltGraph");
    !command && event.key().chars().count() == 1
}

/// Gives a key to the canvas, which is where they're heard. A field keeps what types in it.
pub fn pass_on(event: &KeyboardEvent, letters: bool) {
    let types = is_composing(event) || (is_typing(event) && event.type_() == "keydown");
    if is_browsers(event) || (types && !letters) {
        return;
    }
    let Some(canvas) = canvas() else { return };
    let init = KeyboardEventInit::new();
    init.set_key(&event.key());
    init.set_code(&event.code());
    init.set_location(event.location());
    init.set_repeat(event.repeat());
    init.set_shift_key(event.shift_key());
    init.set_ctrl_key(event.ctrl_key());
    init.set_alt_key(event.alt_key());
    init.set_meta_key(event.meta_key());
    event.prevent_default();
    if let Ok(copy) = KeyboardEvent::new_with_keyboard_event_init_dict(&event.type_(), &init) {
        canvas.dispatch_event(&copy).ok();
    }
}

pub fn focus(area: &HtmlElement) {
    let options = FocusOptions::new();
    options.set_prevent_scroll(true);
    area.focus_with_options(&options).ok();
}

/// winit gives the canvas the focus at every press, which would put a phone's keyboard away and bring it back.
pub fn keep_focus(canvas: &HtmlCanvasElement) {
    thread_local!(static KEPT: Cell<bool> = const { Cell::new(false) });
    if KEPT.replace(true) {
        return;
    }
    let Ok(own) = Reflect::get(canvas, &"focus".into()).and_then(|own| own.dyn_into::<Function>()) else { return };
    let held = canvas.clone();
    let given = Closure::<dyn FnMut()>::new(move || {
        if with(|field| field.following.is_some()) != Some(true) && !holds_focus() {
            own.call0(&held).ok();
        }
    });
    Reflect::set(canvas, &"focus".into(), given.as_ref()).ok();
    given.forget();
}

pub fn prepare(canvas: &HtmlCanvasElement) {
    keep_focus(canvas);
    let made = document().and_then(|document| Some((Area::made(&document, false)?, Area::made(&document, true)?)));
    let Some((area, other)) = made else { return };
    for area in [&area, &other] {
        let element = area.element();
        for name in ["keydown", "keyup"] {
            hear(Some(element.clone()), name, false, |event: KeyboardEvent| pass_on(&event, false));
        }
        hear(Some(element.clone()), "compositionstart", false, |_: Event| {
            with(|field| field.composing = true);
        });
        hear(Some(element.clone()), "compositionupdate", false, |event: CompositionEvent| {
            if with(|field| field.several) == Some(true) {
                wake(Wake::Composing(event.data().unwrap_or_default()));
            }
        });
        hear(Some(element.clone()), "compositionend", false, |_: Event| {
            if with(|field| std::mem::take(&mut field.composing) && field.several) == Some(true) {
                wake(Wake::Composing(String::new()));
            }
            wake(Wake::Typed);
        });
        hear(Some(element.clone()), "input", false, |_: Event| wake(Wake::Typed));
    }
    // A phone's keyboard can move the caret too.
    hear(document(), "selectionchange", false, |_: Event| {
        let moved = with(|field| {
            let (_, start, end) = field.agreed;
            field.following.is_some() && !field.composing && field.area.selected() != (start, end)
        });
        if moved == Some(true) {
            wake(Wake::Typed);
        }
    });
    hear(document(), "touchend", false, |_: Event| {
        let area = with(|field| std::mem::take(&mut field.waits_for_lift).then(|| field.area.clone())).flatten();
        if let Some(area) = area {
            focus(area.element());
        }
    });
    let agreed = (String::new(), 0, 0);
    let field = Field {
        area,
        other,
        canvas: canvas.clone(),
        following: None,
        placed: String::new(),
        agreed,
        composing: false,
        several: false,
        waits_for_lift: false,
    };
    FIELD.set(Some(field));
}

pub fn following() -> Option<NodeId> {
    with(|field| field.following).flatten()
}

pub fn id() -> String {
    with(|field| field.area.element().id()).unwrap_or_default()
}

pub fn is_field(element: &Element) -> bool {
    [PLAIN, SECRET].contains(&element.id().as_str())
}

/// Says what it stands in for, to a screen reader.
pub fn describe(named: &[(&'static str, String)], role: Option<&str>, one_line: bool) {
    let Some((area, other)) = with(|field| (field.area.clone(), field.other.clone())) else { return };
    other.element().set_attribute("aria-hidden", "true").ok();
    let area = area.element();
    area.remove_attribute("aria-hidden").ok();
    if area.id() == PLAIN {
        area.set_attribute("role", role.unwrap_or("textbox")).ok();
        area.set_attribute("aria-multiline", if one_line { "false" } else { "true" }).ok();
    }
    for name in ["aria-label", "aria-description", "aria-placeholder"] {
        match named.iter().find(|(given, _)| *given == name) {
            Some((_, words)) if area.get_attribute(name).as_ref() == Some(words) => {}
            Some((_, words)) => drop(area.set_attribute(name, words)),
            None => drop(area.remove_attribute(name)),
        }
    }
}

pub fn hide() {
    if let Some(area) = with(|field| field.area.clone()) {
        area.element().set_attribute("aria-hidden", "true").ok();
    }
}

pub fn follow(typing: Option<Typing>, lifted: bool) {
    let refocus = with(|field| {
        let Some(typing) = typing else {
            field.composing = false;
            field.waits_for_lift = false;
            let left = field.following.take().map(|_| None);
            if left.is_some() {
                // It may have been a password, and other scripts on the page can read it.
                field.area.set_value("");
                field.agreed = (String::new(), 0, 0);
            }
            return left;
        };
        let corner = field.canvas.get_bounding_client_rect();
        let rect = typing.area;
        let placed = format!(
            "{LOOK} left: {}px; top: {}px; width: {}px; height: {}px;",
            corner.left() as f32 + rect.x,
            corner.top() as f32 + rect.y,
            rect.width.max(1.0),
            rect.height.max(1.0)
        );
        let swapped = typing.masked != matches!(field.area, Area::Secret(_));
        if swapped {
            field.area.set_value("");
            // Hidden from a screen reader isn't enough, as a browser overlooks that for one that had the focus.
            field.area.element().set_attribute("style", "display: none;").ok();
            std::mem::swap(&mut field.area, &mut field.other);
            field.placed.clear();
        }
        if placed != field.placed {
            field.area.element().set_attribute("style", &placed).ok();
            field.placed = placed;
        }
        let new = swapped || field.following != Some(typing.id);
        if new {
            field.composing = false;
            let plain = if typing.masked { "off" } else { "on" };
            let area = field.area.element();
            area.set_attribute("autocorrect", plain).ok();
            area.set_attribute("autocapitalize", if typing.masked { "off" } else { "sentences" }).ok();
            area.set_attribute("enterkeyhint", if typing.multiline { "enter" } else { "done" }).ok();
        }
        field.following = Some(typing.id);
        if !field.composing {
            field.several = typing.several;
            let (start, end) = (typing.caret.min(typing.anchor), typing.caret.max(typing.anchor));
            let wanted = (units(&typing.text, start), units(&typing.text, end));
            if field.area.value() != typing.text {
                field.area.set_value(&typing.text);
            }
            if field.area.selected() != wanted {
                field.area.select(wanted.0, wanted.1);
            }
            field.agreed = (typing.text, wanted.0, wanted.1);
        }
        if lifted {
            field.waits_for_lift = true;
            return None;
        }
        new.then(|| Some(field.area.clone()))
    });
    match refocus.flatten() {
        Some(Some(area)) => focus(area.element()),
        Some(None) => {
            if let Some(canvas) = with(|field| field.canvas.clone()) {
                canvas.focus().ok();
            }
        }
        None => {}
    }
}

pub struct Typed {
    pub start: usize,
    pub end: usize,
    pub with: String,
    pub anchor: usize,
    pub caret: usize,
}

pub fn typed() -> Option<Typed> {
    with(|field| {
        field.following?;
        if field.composing && field.several {
            return None;
        }
        let after = field.area.value().replace('\r', "");
        let (start, end) = field.area.selected();
        if field.agreed == (after.clone(), start, end) {
            return None;
        }
        let before = std::mem::replace(&mut field.agreed, (after.clone(), start, end)).0;
        let same = |pair: &((usize, char), (usize, char))| pair.0.1 == pair.1.1;
        let head = before.char_indices().zip(after.char_indices()).take_while(same).last();
        let head = head.map_or(0, |((at, letter), _)| at + letter.len_utf8());
        let ends = before[head..].chars().rev().zip(after[head..].chars().rev());
        let tail: usize = ends.take_while(|(one, other)| one == other).map(|(letter, _)| letter.len_utf8()).sum();
        Some(Typed {
            start: head,
            end: before.len() - tail,
            with: after[head..after.len() - tail].to_owned(),
            anchor: bytes(&after, start),
            caret: bytes(&after, end),
        })
    })
    .flatten()
}
