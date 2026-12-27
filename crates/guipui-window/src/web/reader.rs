//! The interface as elements of the page, unseen over what's drawn, for screen readers. It's told of changes as the
//! adapters for other systems are, and asks for things the same way.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use accesskit::{Action, ActionData, ActionRequest, Live, Node, NodeId, Role, Toggled, TreeId, TreeUpdate};
use accesskit_winit::{Event as Asked, WindowEvent as Asks};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, Event, HtmlCanvasElement, HtmlInputElement, KeyboardEvent, MouseEvent};
use winit::window::WindowId;

use crate::Wake;
use crate::web::typing::{self, focus, keep_focus, pass_on};
use crate::web::{canvas, document, hear, wake};

const LOOK: &str = "position: fixed; margin: 0; padding: 0; border: 0; overflow: hidden; opacity: 0; \
                    pointer-events: none; transform: translate(0);";
const PLACED: &str = "position: fixed; margin: 0; padding: 0; border: 0; outline: 0; overflow: hidden; \
                      white-space: pre; pointer-events: none;";
const NAMED: &str = "guipui-";
/// Milliseconds. Often enough to follow, and seldom enough not to slow an animation.
const BETWEEN: f64 = 100.0;

struct Shown {
    element: Element,
    tag: &'static str,
    node: Node,
    attributes: Vec<(&'static str, String)>,
    words: String,
}

struct Page {
    window: WindowId,
    layer: Element,
    canvas: HtmlCanvasElement,
    root: NodeId,
    shown: HashMap<NodeId, Shown>,
    /// The field the page's own is standing in for.
    typed: Option<NodeId>,
    /// What to call it all, once.
    titled: Option<String>,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    static FOCUSED: Cell<Option<NodeId>> = const { Cell::new(None) };
}

fn with<Answer>(ask: impl FnOnce(&mut Page) -> Answer) -> Option<Answer> {
    PAGE.with(|page| page.try_borrow_mut().ok()?.as_mut().map(ask))
}

pub fn holds_focus() -> bool {
    let now = document().and_then(|document| document.active_element());
    with(|page| now.is_some_and(|now| page.layer.contains(Some(&now)))) == Some(true)
}

fn role(node: &Node) -> Option<&'static str> {
    Some(match node.role() {
        Role::Button => "button",
        Role::CheckBox => "checkbox",
        Role::Switch => "switch",
        Role::Slider => "slider",
        Role::TextInput | Role::MultilineTextInput | Role::PasswordInput => "textbox",
        Role::Tab => "tab",
        Role::TabList => "tablist",
        Role::TabPanel => "tabpanel",
        Role::Menu => "menu",
        Role::MenuItem if node.toggled().is_some() => "menuitemcheckbox",
        Role::MenuItem => "menuitem",
        Role::Dialog => "dialog",
        Role::List => "list",
        Role::ListItem => "listitem",
        Role::Grid => "grid",
        Role::Row => "row",
        Role::GridCell => "gridcell",
        Role::ColumnHeader => "columnheader",
        Role::RowHeader => "rowheader",
        Role::Heading => "heading",
        Role::Image => "img",
        Role::Link => "link",
        Role::RadioButton => "radio",
        Role::RadioGroup => "radiogroup",
        Role::ComboBox | Role::EditableComboBox => "combobox",
        Role::ListBox => "listbox",
        Role::ListBoxOption => "option",
        Role::SpinButton => "spinbutton",
        Role::Tree => "tree",
        Role::TreeItem => "treeitem",
        Role::ProgressIndicator => "progressbar",
        Role::Meter => "meter",
        Role::Tooltip => "tooltip",
        Role::Alert => "alert",
        Role::Status => "status",
        Role::Log => "log",
        Role::Toolbar => "toolbar",
        Role::Figure | Role::GraphicsDocument => "figure",
        Role::Document => "document",
        Role::Splitter => "separator",
        Role::Group | Role::Canvas | Role::ScrollView => "group",
        _ => return None,
    })
}

fn is_field(node: &Node) -> bool {
    matches!(
        node.role(),
        Role::TextInput | Role::MultilineTextInput | Role::PasswordInput | Role::EditableComboBox | Role::ComboBox
    )
}

/// A phone's screen reader can only move a slider that's a real one.
fn is_range(node: &Node) -> bool {
    node.role() == Role::Slider && node.min_numeric_value().is_some() && node.max_numeric_value().is_some()
}

fn number(value: f64) -> String {
    (value as f32).to_string()
}

fn named(node: &Node) -> Vec<(&'static str, String)> {
    let mut made = Vec::new();
    let words = [
        ("aria-label", node.label()),
        ("aria-description", node.description()),
        ("aria-placeholder", node.placeholder()),
    ];
    made.extend(words.into_iter().filter_map(|(name, words)| Some((name, words?.to_owned()))));
    made
}

fn attributes(node: &Node) -> Vec<(&'static str, String)> {
    let mut made = named(node);
    let mut add = |name: &'static str, value: Option<String>| made.extend(value.map(|value| (name, value)));
    let range = is_range(node);
    add("role", role(node).filter(|_| !range).map(str::to_owned));
    let (least, most) = if range { ("min", "max") } else { ("aria-valuemin", "aria-valuemax") };
    add(least, node.min_numeric_value().map(number));
    add(most, node.max_numeric_value().map(number));
    if range {
        let step = node.numeric_value_step().filter(|step| *step > 0.0);
        add("type", Some("range".to_owned()));
        add("step", Some(step.map_or("any".to_owned(), number)));
    } else {
        add("aria-valuenow", node.numeric_value().map(number));
    }
    if node.numeric_value().is_some() {
        add("aria-valuetext", node.value().map(str::to_owned));
    }
    let on = node.toggled().map(|toggled| (toggled == Toggled::True).to_string());
    add(if node.role() == Role::Button { "aria-pressed" } else { "aria-checked" }, on);
    let selected = node.is_selected().map(|selected| selected.to_string());
    let checks = node.role() == Role::RadioButton && node.toggled().is_none();
    add(if checks { "aria-checked" } else { "aria-selected" }, selected);
    add("aria-expanded", node.is_expanded().map(|expanded| expanded.to_string()));
    add("aria-disabled", node.is_disabled().then(|| "true".to_owned()));
    add("aria-modal", node.is_modal().then(|| "true".to_owned()));
    add("aria-readonly", (node.is_read_only() && is_field(node)).then(|| "true".to_owned()));
    add("aria-multiline", (node.role() == Role::MultilineTextInput).then(|| "true".to_owned()));
    let live = node.live().map(|live| match live {
        Live::Off => "off",
        Live::Polite => "polite",
        Live::Assertive => "assertive",
    });
    add("aria-live", live.map(str::to_owned));
    let from_one = |place: usize| (place + 1).to_string();
    add("aria-level", node.level().map(from_one));
    add("aria-posinset", node.position_in_set().map(from_one));
    let list = node.role() == Role::List;
    add("aria-setsize", node.size_of_set().filter(|_| !list).map(|size| size.to_string()));
    let table = matches!(node.role(), Role::GridCell | Role::Row | Role::ColumnHeader | Role::RowHeader);
    add(if table { "aria-rowindex" } else { "aria-posinset" }, node.row_index().map(from_one));
    add("aria-colindex", node.column_index().filter(|_| table).map(from_one));
    add("aria-rowcount", node.row_count().map(|count| count.to_string()));
    add("aria-colcount", node.column_count().map(|count| count.to_string()));
    let focusable = node.supports_action(Action::Focus) || range;
    add("tabindex", focusable.then(|| "-1".to_owned()));
    add(
        "style",
        Some(node.bounds().map_or(PLACED.to_owned(), |area| {
            let (width, height) = ((area.x1 - area.x0).max(1.0), (area.y1 - area.y0).max(1.0));
            format!("{PLACED} left: {}px; top: {}px; width: {width}px; height: {height}px;", area.x0, area.y0)
        })),
    );
    made
}

fn id_of(element: &Element) -> Option<NodeId> {
    element.id().strip_prefix(NAMED)?.parse().ok().map(NodeId)
}

fn ask(action: Action, id: NodeId, data: Option<ActionData>) {
    let Some(window_id) = with(|page| page.window) else { return };
    let request = ActionRequest { action, target_tree: TreeId::ROOT, target_node: id, data };
    wake(Wake::Access(Asked { window_id, window_event: Asks::ActionRequested(request) }));
}

fn target(event: &Event) -> Option<(NodeId, Element)> {
    let element: Element = event.target()?.dyn_into().ok()?;
    Some((id_of(&element)?, element))
}

fn supports(id: NodeId, action: Action) -> bool {
    with(|page| page.shown.get(&id).is_some_and(|shown| shown.node.supports_action(action))) == Some(true)
}

fn listen(layer: &Element) {
    let layer = || Some(layer.clone());
    for name in ["keydown", "keyup"] {
        hear(layer(), name, false, |event: KeyboardEvent| pass_on(&event, true));
    }
    // Nothing here is under a pointer, so these are a screen reader's.
    hear(layer(), "click", false, |event: MouseEvent| {
        let Some((id, _)) = target(&event) else { return };
        let action = [Action::Click, Action::Focus].into_iter().find(|action| supports(id, *action));
        if let Some(action) = action {
            ask(action, id, None);
        }
    });
    hear(layer(), "contextmenu", false, |event: MouseEvent| {
        event.prevent_default();
        if let Some((id, _)) = target(&event).filter(|(id, _)| supports(*id, Action::ShowContextMenu)) {
            ask(Action::ShowContextMenu, id, None);
        }
    });
    hear(layer(), "input", false, |event: Event| {
        let Some((id, element)) = target(&event) else { return };
        if let Ok(slider) = element.dyn_into::<HtmlInputElement>() {
            ask(Action::SetValue, id, Some(ActionData::NumericValue(slider.value_as_number())));
        }
    });
    hear(layer(), "focusin", false, |event: Event| {
        let Some((id, _)) = target(&event) else { return };
        if FOCUSED.get() != Some(id) && supports(id, Action::Focus) {
            FOCUSED.set(Some(id));
            ask(Action::Focus, id, None);
        }
    });
}

impl Page {
    fn new(window: WindowId, canvas: HtmlCanvasElement) -> Option<Page> {
        let layer = document()?.create_element("div").ok()?;
        layer.set_attribute("style", LOOK).ok()?;
        canvas.parent_node()?.insert_before(&layer, canvas.next_sibling().as_ref()).ok()?;
        listen(&layer);
        keep_focus(&canvas);
        Some(Page { window, layer, canvas, root: NodeId(0), shown: HashMap::new(), typed: None, titled: None })
    }

    fn show(&mut self, id: NodeId, node: Node) -> Option<()> {
        let tag = if is_range(&node) { "input" } else { "div" };
        let mut before = self.shown.remove(&id);
        if let Some(changed) = before.take_if(|before| before.tag != tag) {
            changed.element.remove();
        }
        let mut shown = match before {
            Some(shown) => shown,
            None => {
                let element = document()?.create_element(tag).ok()?;
                element.set_id(&format!("{NAMED}{}", id.0));
                Shown { element, tag, node: node.clone(), attributes: Vec::new(), words: String::new() }
            }
        };
        let stands_in = self.typed == Some(id);
        let mut attributes = attributes(&node);
        if stands_in {
            attributes.retain(|(name, _)| *name == "style");
            attributes.push(("aria-owns", typing::id()));
        }
        for (name, _) in &shown.attributes {
            if !attributes.iter().any(|(kept, _)| kept == name) {
                shown.element.remove_attribute(name).ok();
            }
        }
        for attribute in &attributes {
            if !shown.attributes.contains(attribute) {
                shown.element.set_attribute(attribute.0, &attribute.1).ok();
            }
        }
        if let (Some(slider), Some(value)) = (shown.element.dyn_ref::<HtmlInputElement>(), node.numeric_value()) {
            let value = number(value);
            if slider.value() != value {
                slider.set_value(&value);
            }
        }
        let words = match node.numeric_value() {
            Some(_) => None,
            None => node.value().filter(|_| !stands_in),
        };
        let words = words.map(str::to_owned).unwrap_or_else(|| self.written(&node, stands_in));
        if words != shown.words {
            if shown.words.is_empty() {
                let written = document()?.create_text_node(&words);
                shown.element.insert_before(&written, shown.element.first_child().as_ref()).ok();
            } else if let Some(written) = shown.element.first_child() {
                if words.is_empty() {
                    shown.element.remove_child(&written).ok();
                } else {
                    written.set_node_value(Some(&words));
                }
            }
        }
        (shown.words, shown.attributes, shown.node) = (words, attributes, node);
        self.shown.insert(id, shown);
        Some(())
    }

    /// What's in a field that isn't being typed in.
    fn written(&self, node: &Node, stands_in: bool) -> String {
        if stands_in || !is_field(node) {
            return String::new();
        }
        let runs = node.children().iter().filter_map(|run| self.shown.get(run));
        runs.filter(|run| run.node.role() == Role::TextRun).filter_map(|run| run.node.value()).collect()
    }

    /// Puts what's in each where it goes. Moving an element takes the focus from it, so only what's out of place moves.
    fn arrange(&self, id: NodeId) {
        let Some(shown) = self.shown.get(&id) else { return };
        let holder = if id == self.root { &self.layer } else { &shown.element };
        let rows = shown.node.size_of_set().filter(|_| shown.node.role() == Role::List).map(|rows| rows.to_string());
        let mut next = holder.first_element_child();
        for child in shown.node.children() {
            let Some(inside) = self.shown.get(child).filter(|inside| inside.node.role() != Role::TextRun) else {
                continue;
            };
            if let Some(rows) = rows.as_deref().filter(|_| inside.node.row_index().is_some()) {
                inside.element.set_attribute("aria-setsize", rows).ok();
            }
            if next.as_ref() == Some(&inside.element) {
                next = next.and_then(|next| next.next_element_sibling());
            } else {
                holder.insert_before(&inside.element, next.as_deref()).ok();
            }
        }
        while let Some(extra) = next {
            next = extra.next_element_sibling();
            extra.remove();
        }
    }

    fn place(&self) {
        let corner = self.canvas.get_bounding_client_rect();
        let size = self.canvas.parent_element().map_or((0, 0), |page| (page.client_width(), page.client_height()));
        let style = format!(
            "{LOOK} left: {}px; top: {}px; width: {}px; height: {}px;",
            corner.left(),
            corner.top(),
            size.0,
            size.1
        );
        if self.layer.get_attribute("style").as_deref() != Some(&style) {
            self.layer.set_attribute("style", &style).ok();
        }
    }

    fn change(&mut self, update: TreeUpdate) {
        if let Some(tree) = &update.tree {
            self.root = tree.root;
        }
        self.place();
        let mut changed: Vec<NodeId> = Vec::with_capacity(update.nodes.len());
        let (runs, others): (Vec<_>, Vec<_>) =
            update.nodes.into_iter().partition(|(_, node)| node.role() == Role::TextRun);
        let rewritten: HashSet<NodeId> = runs.iter().map(|(id, _)| *id).collect();
        for (id, node) in runs {
            if let Some(shown) = self.shown.get_mut(&id) {
                shown.node = node;
            } else {
                let Some(element) = document().and_then(|document| document.create_element("div").ok()) else { return };
                let shown = Shown { element, tag: "div", node, attributes: Vec::new(), words: String::new() };
                self.shown.insert(id, shown);
            }
        }
        let typed = typing::following()
            .map(|id| NodeId(id.0))
            .filter(|id| self.shown.contains_key(id) || others.iter().any(|(changed, _)| changed == id));
        let was_typed = std::mem::replace(&mut self.typed, typed);
        for (id, node) in others {
            if id == self.root {
                self.titled = node.label().map(str::to_owned);
            }
            self.show(id, node);
            changed.push(id);
        }
        let again: Vec<NodeId> = self
            .shown
            .iter()
            .filter(|(id, shown)| {
                let swapped = was_typed != typed && [was_typed, typed].contains(&Some(**id));
                swapped || (is_field(&shown.node) && shown.node.children().iter().any(|run| rewritten.contains(run)))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in again {
            if let Some(node) = self.shown.get(&id).map(|shown| shown.node.clone()) {
                self.show(id, node);
            }
        }
        for id in &changed {
            self.arrange(*id);
        }
        if !changed.is_empty() {
            self.forget_removed();
        }
        if let Some(field) = typed.and_then(|id| self.shown.get(&id)) {
            typing::describe(&named(&field.node), role(&field.node), field.node.role() != Role::MultilineTextInput);
        } else if was_typed.is_some() {
            typing::hide();
        }
        if let Some(title) = self.titled.take() {
            self.canvas.set_attribute("role", "img").ok();
            let page = || document().map(|document| document.title()).unwrap_or_default();
            let title = if title.is_empty() { page() } else { title };
            self.canvas.set_attribute("aria-label", &title).ok();
        }
    }

    fn forget_removed(&mut self) {
        let mut reached = HashSet::with_capacity(self.shown.len());
        let mut left = vec![self.root];
        while let Some(id) = left.pop() {
            if let Some(shown) = self.shown.get(&id).filter(|_| reached.insert(id)) {
                left.extend(shown.node.children());
            }
        }
        self.shown.retain(|id, _| reached.contains(id));
    }

    /// The element to give the focus to, if it's ours to give and not there already.
    fn focus_wanted(&self, id: NodeId) -> Option<Element> {
        // Its menu takes the focus from a field, but a phone would put its keyboard away.
        let touched = web_sys::window().is_some_and(|window| window.navigator().max_touch_points() > 0);
        if self.typed.is_some() || (touched && typing::following().is_some()) {
            return None;
        }
        let holder: &Element = &self.canvas;
        let wanted = match self.shown.get(&id) {
            Some(shown) if id != self.root => &shown.element,
            _ => holder,
        };
        let now = document()?.active_element();
        let ours = now.as_ref().is_none_or(|now| {
            now == holder || self.layer.contains(Some(now)) || typing::is_field(now) || now.tag_name() == "BODY"
        });
        (ours && now.as_ref() != Some(wanted)).then(|| wanted.clone())
    }
}

pub struct Adapter {
    last: f64,
    waits: bool,
}

fn now() -> f64 {
    web_sys::window().and_then(|window| window.performance()).map_or(0.0, |clock| clock.now())
}

fn after(milliseconds: f64) {
    let look = Closure::once_into_js(|| wake(Wake::Announce));
    if let Some(window) = web_sys::window() {
        let function = look.unchecked_ref();
        window.set_timeout_with_callback_and_timeout_and_arguments_0(function, milliseconds.ceil() as i32).ok();
    }
}

impl Adapter {
    /// A page isn't told whether anything reads it, so it's always there to be read.
    pub fn new(window: WindowId) -> Adapter {
        PAGE.set(canvas().and_then(|canvas| Page::new(window, canvas)));
        wake(Wake::Access(Asked { window_id: window, window_event: Asks::InitialTreeRequested }));
        Adapter { last: f64::MIN, waits: false }
    }

    /// Called once it's been waited for.
    pub fn due(&mut self) {
        self.waits = false;
    }

    pub fn update_if_active(&mut self, updater: impl FnOnce() -> TreeUpdate) {
        let since = now() - self.last;
        if since < BETWEEN {
            if !std::mem::replace(&mut self.waits, true) {
                after(BETWEEN - since);
            }
            return;
        }
        self.last = now();
        let update = updater();
        let focused = update.focus;
        let wanted = with(|page| {
            page.change(update);
            FOCUSED.set((focused != page.root).then_some(focused));
            page.focus_wanted(focused)
        });
        if let Some(element) = wanted.flatten() {
            focus(element.unchecked_ref());
        }
    }
}
