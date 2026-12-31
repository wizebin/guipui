//! What elements are and can do, for screen readers, tests and AI clients.

use std::sync::Arc;

use crate::element::handlers::{Handlers, NamedAction};
use crate::geometry::{Axis, Point, Rect, Size};
use crate::id::NodeId;
use crate::text::rich::HOLE;
use crate::ui::layout::{Content, Layout, Node};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Role {
    Button,
    Checkbox,
    Switch,
    Slider,
    TextInput,
    Tab,
    TabList,
    TabPanel,
    Menu,
    MenuItem,
    Dialog,
    List,
    ListItem,
    Grid,
    Row,
    Cell,
    ColumnHeader,
    RowHeader,
    Heading,
    Image,
    Label,
    Group,
    Link,
    Radio,
    RadioGroup,
    ComboBox,
    ListBox,
    Choice,
    SpinButton,
    Tree,
    TreeItem,
    Progress,
    Meter,
    Tooltip,
    Alert,
    Status,
    Log,
    Toolbar,
    Figure,
    Chart,
    Canvas,
    Document,
    Separator,
    ScrollArea,
}

impl Role {
    pub const ALL: &[Role] = &[
        Role::Button,
        Role::Checkbox,
        Role::Switch,
        Role::Slider,
        Role::TextInput,
        Role::Tab,
        Role::TabList,
        Role::TabPanel,
        Role::Menu,
        Role::MenuItem,
        Role::Dialog,
        Role::List,
        Role::ListItem,
        Role::Grid,
        Role::Row,
        Role::Cell,
        Role::ColumnHeader,
        Role::RowHeader,
        Role::Heading,
        Role::Image,
        Role::Label,
        Role::Group,
        Role::Link,
        Role::Radio,
        Role::RadioGroup,
        Role::ComboBox,
        Role::ListBox,
        Role::Choice,
        Role::SpinButton,
        Role::Tree,
        Role::TreeItem,
        Role::Progress,
        Role::Meter,
        Role::Tooltip,
        Role::Alert,
        Role::Status,
        Role::Log,
        Role::Toolbar,
        Role::Figure,
        Role::Chart,
        Role::Canvas,
        Role::Document,
        Role::Separator,
        Role::ScrollArea,
    ];

    pub fn is_container(self) -> bool {
        matches!(
            self,
            Role::Group
                | Role::Dialog
                | Role::Menu
                | Role::List
                | Role::Grid
                | Role::Row
                | Role::TabList
                | Role::TabPanel
                | Role::RadioGroup
                | Role::ListBox
                | Role::Tree
                | Role::Toolbar
                | Role::Figure
                | Role::Chart
                | Role::Canvas
                | Role::Document
                | Role::Log
                | Role::ScrollArea
        )
    }

    fn announces(self) -> Option<Live> {
        match self {
            Role::Alert => Some(Live::Assertive),
            Role::Status | Role::Log => Some(Live::Polite),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Live {
    Off,
    Polite,
    Assertive,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Semantics {
    pub role: Option<Role>,
    pub label: Option<String>,
    pub description: Option<String>,
    pub checked: Option<bool>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    pub value: Option<f32>,
    pub value_text: Option<String>,
    pub range: Option<Range>,
    pub live: Option<Live>,
    pub level: Option<usize>,
    pub position: Option<(usize, usize)>,
    pub disabled: bool,
    pub hidden: bool,
    pub private: bool,
    pub confirm: bool,
}

impl Semantics {
    pub(crate) fn under(&self, outer: &Semantics) -> Semantics {
        Semantics {
            role: outer.role.or(self.role),
            label: outer.label.clone().or_else(|| self.label.clone()),
            description: outer.description.clone().or_else(|| self.description.clone()),
            checked: outer.checked.or(self.checked),
            selected: outer.selected.or(self.selected),
            expanded: outer.expanded.or(self.expanded),
            value: outer.value.or(self.value),
            value_text: outer.value_text.clone().or_else(|| self.value_text.clone()),
            range: outer.range.or(self.range),
            live: outer.live.or(self.live),
            level: outer.level.or(self.level),
            position: outer.position.or(self.position),
            disabled: outer.disabled || self.disabled,
            hidden: outer.hidden || self.hidden,
            private: outer.private || self.private,
            confirm: outer.confirm || self.confirm,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub name: Arc<str>,
    pub description: Arc<str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrolling {
    pub offset: Point,
    pub furthest: Point,
    pub view: Size,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccessNode {
    pub id: NodeId,
    pub parent: Option<usize>,
    pub role: Role,
    pub name: String,
    pub labelled: bool,
    pub tells: bool,
    pub description: Option<String>,
    pub rect: Rect,
    pub whole: Rect,
    pub key: Option<String>,
    pub focused: bool,
    pub focusable: bool,
    pub pressable: bool,
    pub checked: Option<bool>,
    pub selected: Option<bool>,
    pub expanded: Option<bool>,
    pub value: Option<f32>,
    pub value_text: Option<String>,
    pub range: Option<Range>,
    /// Never given for a password.
    pub text: Option<String>,
    pub placeholder: Option<String>,
    pub masked: bool,
    pub multiline: bool,
    pub editable: bool,
    pub submits: bool,
    pub adjustable: bool,
    pub has_menu: bool,
    pub dismissable: bool,
    pub actions: Vec<Named>,
    pub live: Live,
    pub level: Option<usize>,
    pub position: Option<(usize, usize)>,
    pub extent: Option<(usize, usize)>,
    pub cell: Option<(usize, usize)>,
    pub scrolling: Option<Scrolling>,
    pub modal: bool,
    pub blocked: bool,
    pub disabled: bool,
    pub private: bool,
    pub confirm: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum AccessAction {
    Activate,
    Focus,
    SetValue(f32),
    Increment,
    Decrement,
    SetText(String),
    ReplaceSelection(String),
    /// Byte indices into what the field shows, which for a password is its dots.
    Select {
        anchor: usize,
        caret: usize,
    },
    Submit,
    Expand,
    Collapse,
    ScrollIntoView,
    ScrollBy(Point),
    ScrollTo(Point),
    ShowRow(usize),
    OpenMenu,
    Dismiss,
    Named(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refusal {
    Gone,
    Hidden,
    Disabled,
    Blocked,
    Unsupported,
    BadValue,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Refusal::Gone => "it isn't in the interface any more",
            Refusal::Hidden => "it can't be seen or reached",
            Refusal::Disabled => "it's disabled",
            Refusal::Blocked => "something modal is open over it",
            Refusal::Unsupported => "it doesn't do that",
            Refusal::BadValue => "it doesn't take that value",
        })
    }
}

impl std::error::Error for Refusal {}

/// Where a click would land, from [`crate::ui::Ui::aim`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub position: Point,
    /// Something there is marked `needs_confirmation`.
    pub confirm: bool,
    pub private: bool,
}

fn role_of<M>(layout: &Layout<M>, node: &Node<M>) -> Option<Role> {
    let semantics = node.semantics.as_deref();
    if let Some(role) = semantics.and_then(|semantics| semantics.role) {
        return Some(role);
    }
    let labelled = semantics.is_some_and(|semantics| semantics.label.is_some());
    if node.entry.is_some() {
        return Some(Role::TextInput);
    }
    match &node.content {
        Content::Input(_) => return Some(Role::TextInput),
        Content::Text(_) => return Some(Role::Label),
        Content::Image(_) | Content::Strokes(_) => return labelled.then_some(Role::Image),
        Content::None => {}
    }
    let handlers = node.handlers.as_deref();
    let in_grid = || node.parent.is_some_and(|parent| layout.nodes[parent].across.is_some());
    if handlers.is_some_and(|handlers| handlers.press.is_some()) {
        Some(Role::Button)
    } else if handlers.is_some_and(|handlers| handlers.adjust.is_some()) {
        Some(Role::Slider)
    } else if node.extent.is_some() {
        Some(if node.across.is_some() { Role::Grid } else { Role::List })
    } else if node.cell.is_some() {
        Some(if in_grid() { Role::Cell } else { Role::ListItem })
    } else if semantics.is_some_and(|semantics| semantics.live.is_some()) {
        Some(Role::Status)
    } else if node.tracks().any(|info| info.max_offset() > 0.5) {
        Some(Role::ScrollArea)
    } else {
        let acts = handlers.is_some_and(|handlers| !handlers.actions.is_empty());
        let marked = semantics.is_some_and(|semantics| semantics.private || semantics.description.is_some());
        (labelled || acts || marked || node.focusable).then_some(Role::Group)
    }
}

fn said(text: &str) -> String {
    text.replace(HOLE, "")
}

/// All but what floats from it, as an open menu isn't the name of its button.
fn text_within<M>(layout: &Layout<M>, index: usize) -> (String, bool) {
    let mut words: Vec<String> = Vec::new();
    let mut private = false;
    let mut afloat = None;
    for (at, node) in layout.nodes.iter().enumerate().skip(index + 1) {
        if !layout.is_within(at, index) {
            break;
        }
        if afloat.is_some_and(|float| layout.is_within(at, float)) {
            continue;
        }
        if node.floating {
            afloat = Some(at);
            continue;
        }
        private |= node.semantics.as_ref().is_some_and(|semantics| semantics.private);
        if let Content::Text(content) = &node.content {
            words.push(said(&content.text));
        }
    }
    (words.join(" "), private)
}

fn scrolling_of<M>(node: &Node<M>) -> Option<Scrolling> {
    node.scroll?;
    let mut scrolling = Scrolling {
        offset: Point::ZERO,
        furthest: Point::ZERO,
        view: node.scroll.map_or(Size::ZERO, |info| info.viewport.size()),
    };
    for info in node.tracks() {
        match info.axis {
            Axis::Horizontal => {
                (scrolling.offset.x, scrolling.furthest.x) = (info.offset as f32, info.max_offset() as f32)
            }
            Axis::Vertical => {
                (scrolling.offset.y, scrolling.furthest.y) = (info.offset as f32, info.max_offset() as f32)
            }
        }
    }
    Some(scrolling)
}

pub fn access_tree<M>(layout: &Layout<M>, focused: Option<NodeId>) -> Vec<AccessNode> {
    describe(layout, focused, None)
}

#[derive(Clone, Copy, Default)]
struct Inherited {
    nearest: Option<usize>,
    hidden: bool,
    named: bool,
    private: bool,
    confirm: bool,
    in_scope: bool,
}

pub(crate) fn describe<M>(layout: &Layout<M>, focused: Option<NodeId>, scope: Option<usize>) -> Vec<AccessNode> {
    let plain = Semantics::default();
    let mut tree: Vec<AccessNode> = Vec::new();
    let mut inherited: Vec<Inherited> = Vec::with_capacity(layout.nodes.len());
    for (index, node) in layout.nodes.iter().enumerate() {
        let above = node.parent.map(|parent| inherited[parent]).unwrap_or_default();
        let semantics = node.semantics.as_deref().unwrap_or(&plain);
        let mut below = Inherited {
            hidden: above.hidden || semantics.hidden,
            private: above.private || semantics.private,
            confirm: above.confirm || semantics.confirm,
            in_scope: above.in_scope || scope == Some(index),
            ..above
        };
        let spoken_for = above.named && matches!(node.content, Content::Text(_));
        let role = role_of(layout, node).filter(|_| !below.hidden && !spoken_for);
        let Some(role) = role else {
            inherited.push(below);
            continue;
        };
        let handlers = node.handlers.as_deref();
        let input = match &node.content {
            Content::Input(content) => Some(content),
            _ => None,
        };
        let mut tells = false;
        let name = match (&semantics.label, &node.content) {
            (Some(label), _) => label.clone(),
            (None, Content::Text(content)) => said(&content.text),
            (None, Content::Input(content)) => content.placeholder.as_deref().unwrap_or_default().to_owned(),
            (None, _) if role.is_container() => String::new(),
            (None, _) => {
                below.named = true;
                let (words, private) = text_within(layout, index);
                tells = private;
                words
            }
        };
        below.nearest = Some(tree.len());
        inherited.push(below);
        let hint = node.hint.as_deref().filter(|hint| *hint != name);
        let place = node.cell.zip(node.parent.and_then(|parent| layout.nodes[parent].extent));
        let in_list = node.parent.is_some_and(|parent| layout.nodes[parent].across.is_none());
        let has = |present: fn(&Handlers<M>) -> bool| handlers.is_some_and(present);
        tree.push(AccessNode {
            id: node.id,
            parent: above.nearest,
            role,
            name,
            labelled: semantics.label.is_some(),
            tells,
            description: semantics.description.clone().or_else(|| hint.map(str::to_owned)),
            rect: node.visible_rect(),
            whole: node.rect,
            key: node.key.clone(),
            focused: focused == Some(node.id),
            focusable: node.focusable,
            pressable: has(|handlers| handlers.press.is_some()),
            checked: semantics.checked,
            selected: semantics.selected,
            expanded: semantics.expanded,
            value: semantics.value,
            value_text: semantics.value_text.clone(),
            range: semantics.range,
            text: input
                .filter(|content| !content.masked)
                .map(|content| content.text.text.to_string())
                .or_else(|| node.entry.as_ref().map(|entry| entry.text.to_string())),
            placeholder: input.and_then(|content| content.placeholder.as_deref().map(str::to_owned)),
            masked: input.is_some_and(|content| content.masked),
            multiline: input.is_some_and(|content| content.multiline)
                || node.entry.as_ref().is_some_and(|entry| entry.multiline),
            editable: input.is_some() && has(|handlers| handlers.change.is_some() || handlers.rich.is_some())
                || node.entry.is_some() && has(|handlers| handlers.replaced.is_some()),
            submits: input.is_some() && has(|handlers| handlers.submit.is_some()),
            adjustable: has(|handlers| handlers.adjust.is_some())
                || (semantics.value.is_some() && has(|handlers| handlers.nav.is_some())),
            has_menu: node.has_text_menu() || has(|handlers| handlers.context.is_some()),
            dismissable: has(|handlers| handlers.dismiss.is_some() || handlers.back.is_some()),
            actions: handlers.map_or_else(Vec::new, |handlers| {
                let named = |action: &NamedAction<M>| Named {
                    name: action.name.clone(),
                    description: action.description.clone(),
                };
                handlers.actions.iter().map(named).collect()
            }),
            live: semantics.live.or(role.announces()).unwrap_or(Live::Off),
            level: semantics.level,
            position: semantics.position.or(place.filter(|_| in_list).map(|((row, _), (rows, _))| (row + 1, rows))),
            extent: node.extent,
            cell: node.cell,
            scrolling: scrolling_of(node),
            modal: node.focus_scope,
            blocked: scope.is_some() && !below.in_scope,
            disabled: node.disabled,
            private: below.private,
            confirm: below.confirm,
        });
    }
    tree
}
