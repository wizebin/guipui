//! Panels side by side and in tabs, which people can arrange.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use guipui::access::Role;
use guipui::component::{Callback, Cx, Setter, component};
use guipui::element::{Element, column, row, stack, text};
use guipui::event::{Direction, PointerEvent, PointerPhase};
use guipui::geometry::{Axis, Insets, Point, Rect};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify, Length};
use guipui::ui::layout::Place;

use crate::menu::{MenuItem, menu, popup};
use crate::theme::{Theme, theme};
use crate::words::{Words, filled, words};

const STILL: f32 = 6.0;
const SPLITTER: f32 = 5.0;
const THINNEST: f32 = 0.06;
const NUDGE: f32 = 0.04;
const EDGE: f32 = 0.28;

/// How panels are arranged. It's only data, to be kept and saved by the application.
#[derive(Clone, Debug, PartialEq)]
pub enum Dock {
    Tabs { panels: Vec<Arc<str>>, shown: usize },
    Split { axis: Axis, parts: Vec<(f32, Dock)> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
    Among(usize),
}

impl Side {
    fn splits(self) -> Option<(Axis, bool)> {
        match self {
            Side::Left => Some((Axis::Horizontal, true)),
            Side::Right => Some((Axis::Horizontal, false)),
            Side::Top => Some((Axis::Vertical, true)),
            Side::Bottom => Some((Axis::Vertical, false)),
            Side::Among(_) => None,
        }
    }
}

impl Dock {
    pub fn tabs<Id: Into<Arc<str>>>(panels: impl IntoIterator<Item = Id>) -> Dock {
        Dock::Tabs { panels: panels.into_iter().map(Into::into).collect(), shown: 0 }
    }

    pub fn row(parts: impl IntoIterator<Item = (f32, Dock)>) -> Dock {
        Dock::Split { axis: Axis::Horizontal, parts: parts.into_iter().collect() }
    }

    pub fn column(parts: impl IntoIterator<Item = (f32, Dock)>) -> Dock {
        Dock::Split { axis: Axis::Vertical, parts: parts.into_iter().collect() }
    }

    pub fn groups(&self) -> Vec<(Vec<usize>, &[Arc<str>])> {
        match self {
            Dock::Tabs { panels, .. } => vec![(Vec::new(), panels)],
            Dock::Split { parts, .. } => {
                let within = |(place, (_, part)): (usize, &'_ (f32, Dock))| {
                    let deeper = part.groups().into_iter();
                    deeper.map(|(path, panels)| ([vec![place], path].concat(), panels.to_vec())).collect::<Vec<_>>()
                };
                let paths: Vec<Vec<usize>> = parts.iter().enumerate().flat_map(within).map(|(path, _)| path).collect();
                paths.into_iter().filter_map(|path| Some((path.clone(), self.panels_at(&path)?))).collect()
            }
        }
    }

    fn at(&self, path: &[usize]) -> Option<&Dock> {
        path.iter().try_fold(self, |dock, place| match dock {
            Dock::Split { parts, .. } => parts.get(*place).map(|(_, part)| part),
            Dock::Tabs { .. } => None,
        })
    }

    fn at_mut(&mut self, path: &[usize]) -> Option<&mut Dock> {
        path.iter().try_fold(self, |dock, place| match dock {
            Dock::Split { parts, .. } => parts.get_mut(*place).map(|(_, part)| part),
            Dock::Tabs { .. } => None,
        })
    }

    fn panels_at(&self, path: &[usize]) -> Option<&[Arc<str>]> {
        match self.at(path)? {
            Dock::Tabs { panels, .. } => Some(panels),
            Dock::Split { .. } => None,
        }
    }

    pub fn find(&self, panel: &str) -> Option<Vec<usize>> {
        let mut groups = self.groups().into_iter();
        groups.find(|(_, panels)| panels.iter().any(|other| &**other == panel)).map(|(path, _)| path)
    }

    pub fn has(&self, panel: &str) -> bool {
        self.find(panel).is_some()
    }

    fn each_group(&mut self, change: &mut impl FnMut(&mut Vec<Arc<str>>, &mut usize)) {
        match self {
            Dock::Tabs { panels, shown } => change(panels, shown),
            Dock::Split { parts, .. } => parts.iter_mut().for_each(|(_, part)| part.each_group(change)),
        }
    }

    /// Brings a panel's tab to the front of its group.
    pub fn show(&self, panel: &str) -> Dock {
        let mut next = self.clone();
        next.each_group(&mut |panels, shown| {
            *shown = panels.iter().position(|other| &**other == panel).unwrap_or(*shown);
        });
        next
    }

    pub fn close(&self, panel: &str) -> Dock {
        let mut next = self.clone();
        next.each_group(&mut |panels, _| {
            panels.iter_mut().filter(|other| &***other == panel).for_each(|other| *other = "".into());
        });
        next.tidied().unwrap_or(Dock::Tabs { panels: Vec::new(), shown: 0 })
    }

    pub fn place(&self, panel: &str, path: &[usize], side: Side) -> Dock {
        if self.panels_at(path).is_none_or(|panels| panels.len() == 1 && &*panels[0] == panel) {
            return self.clone();
        }
        let mut next = self.clone();
        // It leaves a hole for now, so that places found before still hold.
        next.each_group(&mut |panels, _| {
            panels.iter_mut().filter(|other| &***other == panel).for_each(|other| *other = "".into());
        });
        let Some(group) = next.at_mut(path) else { return self.clone() };
        match (side, side.splits()) {
            (Side::Among(place), _) => {
                if let Dock::Tabs { panels, shown } = group {
                    *shown = place.min(panels.len());
                    panels.insert(*shown, panel.into());
                }
            }
            (_, Some((axis, before))) => {
                let old = std::mem::replace(group, Dock::Tabs { panels: Vec::new(), shown: 0 });
                let new = Dock::tabs([panel]);
                let (first, second) = if before { (new, old) } else { (old, new) };
                *group = Dock::Split { axis, parts: vec![(1.0, first), (1.0, second)] };
            }
            _ => {}
        }
        next.tidied().unwrap_or_else(|| self.clone())
    }

    pub fn resize(&self, path: &[usize], part: usize, fraction: f32) -> Dock {
        let mut next = self.clone();
        let Some(Dock::Split { parts, .. }) = next.at_mut(path) else { return next };
        if part == 0 || part >= parts.len() {
            return next;
        }
        let whole: f32 = parts.iter().map(|(share, _)| share).sum();
        let before: f32 = parts[..part - 1].iter().map(|(share, _)| share).sum();
        let both = parts[part - 1].0 + parts[part].0;
        let least = (whole * THINNEST).min(both * 0.5);
        let first = (fraction * whole - before).clamp(least, both - least);
        (parts[part - 1].0, parts[part].0) = (first, both - first);
        next
    }

    fn line_at(parts: &[(f32, Dock)], part: usize) -> f32 {
        let whole: f32 = parts.iter().map(|(share, _)| share).sum();
        parts[..part].iter().map(|(share, _)| share).sum::<f32>() / whole.max(f32::EPSILON)
    }

    fn in_sight(&self) -> Vec<Arc<str>> {
        match self {
            Dock::Tabs { panels, shown } => panels.get(*shown).cloned().into_iter().collect(),
            Dock::Split { parts, .. } => parts.iter().flat_map(|(_, part)| part.in_sight()).collect(),
        }
    }

    fn tidied(self) -> Option<Dock> {
        match self {
            Dock::Tabs { mut panels, mut shown } => {
                while let Some(hole) = panels.iter().position(|panel| panel.is_empty()) {
                    panels.remove(hole);
                    if shown > hole || shown >= panels.len() {
                        shown = shown.saturating_sub(1);
                    }
                }
                (!panels.is_empty()).then_some(Dock::Tabs { panels, shown })
            }
            Dock::Split { axis, parts } => {
                let mut kept: Vec<(f32, Dock)> = Vec::new();
                for (share, part) in parts {
                    match part.tidied() {
                        Some(Dock::Split { axis: inner, parts }) if inner == axis => {
                            let whole: f32 = parts.iter().map(|(share, _)| share).sum();
                            kept.extend(parts.into_iter().map(|(part, dock)| (share * part / whole, dock)));
                        }
                        Some(part) => kept.push((share, part)),
                        None => {}
                    }
                }
                match kept.len() {
                    0 => None,
                    1 => kept.pop().map(|(_, only)| only),
                    _ => Some(Dock::Split { axis, parts: kept }),
                }
            }
        }
    }
}

pub struct Panel<M> {
    pub id: Arc<str>,
    pub title: Arc<str>,
    pub body: Arc<Element<M>>,
    pub closes: bool,
}

impl<M> Panel<M> {
    pub fn new(id: impl Into<Arc<str>>, title: impl Into<Arc<str>>, body: Element<M>) -> Panel<M> {
        Panel { id: id.into(), title: title.into(), body: Arc::new(body), closes: false }
    }

    /// Gives its tab a button to close it.
    pub fn closes(self) -> Panel<M> {
        Panel { closes: true, ..self }
    }
}

impl<M> Clone for Panel<M> {
    fn clone(&self) -> Panel<M> {
        Panel { id: self.id.clone(), title: self.title.clone(), body: self.body.clone(), closes: self.closes }
    }
}

impl<M> PartialEq for Panel<M> {
    fn eq(&self, other: &Panel<M>) -> bool {
        (&self.id, &self.title, self.closes) == (&other.id, &other.title, other.closes)
            && Arc::ptr_eq(&self.body, &other.body)
    }
}

/// Begin with `DockProps::new`, and change what should be different.
pub struct DockProps<M> {
    pub name: Arc<str>,
    pub layout: Dock,
    pub panels: Vec<Panel<M>>,
    pub on_change: Callback<Dock, M>,
}

impl<M> DockProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        layout: Dock,
        panels: Vec<Panel<M>>,
        on_change: Callback<Dock, M>,
    ) -> DockProps<M> {
        DockProps { name: name.into(), layout, panels, on_change }
    }
}

impl<M> Clone for DockProps<M> {
    fn clone(&self) -> DockProps<M> {
        DockProps {
            name: self.name.clone(),
            layout: self.layout.clone(),
            panels: self.panels.clone(),
            on_change: self.on_change.clone(),
        }
    }
}

impl<M> PartialEq for DockProps<M> {
    fn eq(&self, other: &DockProps<M>) -> bool {
        self.name == other.name
            && self.layout == other.layout
            && self.panels == other.panels
            && self.on_change == other.on_change
    }
}

#[derive(Clone, Default)]
struct Places(Arc<Mutex<HashMap<String, Place>>>);

impl Places {
    fn of(&self, what: String) -> Place {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).entry(what).or_default().clone()
    }

    fn tab(&self, panel: &str) -> Place {
        self.of(format!("tab {panel}"))
    }

    fn at(&self, path: &[usize]) -> Place {
        self.of(format!("{path:?}"))
    }
}

/// The panels that have been shown, and so have state.
#[derive(Clone, Default)]
struct Opened(Arc<Mutex<HashSet<Arc<str>>>>);

impl Opened {
    fn with(&self, layout: &Dock) -> HashSet<Arc<str>> {
        let mut opened = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let groups = layout.groups();
        opened.retain(|panel| groups.iter().any(|(_, panels)| panels.contains(panel)));
        opened.extend(layout.in_sight());
        opened.clone()
    }
}

fn target(layout: &Dock, places: &Places, strip: f32, at: Point) -> Option<(Vec<usize>, Side)> {
    let (path, panels) = layout.groups().into_iter().find(|(path, _)| places.at(path).get().contains(at))?;
    let whole = places.at(&path).get();
    if at.y < whole.y + strip {
        let before = panels.iter().position(|panel| at.x < places.tab(panel).get().center().x);
        return Some((path, Side::Among(before.unwrap_or(panels.len()))));
    }
    let body = Rect::new(whole.x, whole.y + strip, whole.width, whole.height - strip);
    let (across, down) = ((at.x - body.x) / body.width, (at.y - body.y) / body.height);
    let sides = [(across, Side::Left), (1.0 - across, Side::Right), (down, Side::Top), (1.0 - down, Side::Bottom)];
    let nearest = sides.into_iter().min_by(|first, second| first.0.total_cmp(&second.0));
    let side = nearest.filter(|(away, _)| *away < EDGE).map_or(Side::Among(panels.len()), |(_, side)| side);
    Some((path, side))
}

fn landing(whole: Rect, side: Side) -> Rect {
    let (half_wide, half_tall) = (whole.width * 0.5, whole.height * 0.5);
    match side {
        Side::Left => Rect { width: half_wide, ..whole },
        Side::Right => Rect { x: whole.x + half_wide, width: half_wide, ..whole },
        Side::Top => Rect { height: half_tall, ..whole },
        Side::Bottom => Rect { y: whole.y + half_tall, height: half_tall, ..whole },
        Side::Among(_) => whole,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Held {
    panel: Arc<str>,
    from: Point,
    at: Point,
    moving: bool,
}

struct Shown<M> {
    props: DockProps<M>,
    theme: Theme,
    words: Arc<Words>,
    places: Places,
    opened: HashSet<Arc<str>>,
    held: Option<Held>,
    hold: Setter<Option<Held>>,
    asked: Option<(Arc<str>, Point)>,
    ask: Setter<Option<(Arc<str>, Point)>>,
}

impl<M: Clone + Send + Sync + 'static> Shown<M> {
    fn change(&self, next: Dock) -> guipui::component::Action<M> {
        self.props.on_change.call(next)
    }

    fn follow(&self, panel: &Arc<str>) -> impl Fn(&PointerEvent) -> Followed<M> + Send + Sync + 'static {
        let (panel, hold, held) = (panel.clone(), self.hold, self.held.clone());
        let (layout, places, on_change) =
            (self.props.layout.clone(), self.places.clone(), self.props.on_change.clone());
        let strip = self.theme.control;
        move |event| {
            let at = event.position;
            match event.phase {
                PointerPhase::Down => {
                    (Some(hold.set(Some(Held { panel: panel.clone(), from: at, at, moving: false }))), None)
                }
                PointerPhase::Move => {
                    let follow = hold.update(move |held| {
                        if let Some(held) = held {
                            held.moving |= (at - held.from).length() > STILL;
                            held.at = at;
                        }
                    });
                    (Some(follow), None)
                }
                PointerPhase::Up if event.cancelled => (Some(hold.set(None)), None),
                PointerPhase::Up => {
                    let dropped = held.as_ref().filter(|held| held.moving);
                    let target = dropped.and_then(|_| target(&layout, &places, strip, at));
                    let next = match (target, dropped) {
                        (Some((path, side)), _) => Some(layout.place(&panel, &path, side)),
                        (None, Some(_)) => None,
                        (None, None) => Some(layout.show(&panel)),
                    };
                    (Some(hold.set(None)), next.filter(|next| *next != layout).map(|next| on_change.call(next)))
                }
            }
        }
    }

    fn tab(&self, panel: &Panel<M>, chosen: bool, place: usize, count: usize) -> Element<M> {
        let (theme, name) = (self.theme, self.props.name.clone());
        let dragged = self.held.as_ref().is_some_and(|held| held.moving && held.panel == panel.id);
        let clear = Color::TRANSPARENT;
        let over = if chosen { theme.accent } else { clear };
        let edge = Border { width: 2.0, colors: Sides { top: over, left: clear, right: clear, bottom: clear } };
        let lit = theme.raised;
        let ink = if chosen && !dragged { theme.text } else { theme.muted };
        let (ask, id) = (self.ask, panel.id.clone());
        let cross = panel.closes.then(|| {
            row()
                .key(format!("{name}-close-{}", panel.id))
                .size(18, 18)
                .radius(4.0)
                .align(Align::Center)
                .justify(Justify::Center)
                .hovered(|paint| Paint { background: Some(theme.line), ..paint })
                .focused(|paint| Paint { background: Some(theme.line), ..paint })
                .cursor(Cursor::Pointer)
                .on_press(self.change(self.props.layout.close(&panel.id)))
                .label(filled(&self.words.close_named, &[&panel.title]))
                .child(text("×").font_size(theme.text_size).color(theme.muted).decorative())
        });
        row()
            .key(format!("{name}-tab-{}", panel.id))
            .place_in(&self.places.tab(&panel.id))
            .height(Length::Fill(1.0))
            .padding(Insets { left: 12.0, right: if panel.closes { 6.0 } else { 12.0 }, ..Insets::ZERO })
            .gap(6)
            .align(Align::Center)
            .paint(Paint {
                background: Some(if chosen { theme.surface } else { clear }),
                border: Some(edge),
                ..Paint::default()
            })
            .focused(|paint| theme.focused(paint))
            .hovered(|paint| Paint { background: Some(if chosen { theme.surface } else { lit }), ..paint })
            .cursor(if dragged { Cursor::Grabbing } else { Cursor::Pointer })
            .on_pointer(self.follow(&panel.id))
            .on_press(self.change(self.props.layout.show(&panel.id)))
            .on_context(move |at| ask.set(Some((id.clone(), at))))
            .role(Role::Tab)
            .label(panel.title.to_string())
            .selected(chosen)
            .position(place + 1, count)
            .child(text(panel.title.to_string()).font_size(theme.text_size - 1.0).color(ink).truncate())
            .child(cross)
    }

    fn group(&self, path: &[usize], panels: &[Arc<str>], shown: usize) -> Element<M> {
        let theme = self.theme;
        let known: Vec<(usize, &Panel<M>)> = panels
            .iter()
            .enumerate()
            .filter_map(|(place, id)| Some((place, self.props.panels.iter().find(|panel| panel.id == *id)?)))
            .collect();
        let tabs = known.iter().map(|(place, panel)| self.tab(panel, *place == shown, *place, panels.len()));
        // Nothing between the dock and this has a key, so its id, and so its state, is the same wherever it's moved to.
        let kept = known.iter().filter(|(place, panel)| *place == shown || self.opened.contains(&panel.id));
        let bodies = kept.map(|(place, panel)| {
            column()
                .key(format!("{}-panel-{}", self.props.name, panel.id))
                .label(panel.title.to_string())
                .role(Role::Group)
                .expand(1)
                .width(Length::Fill(1.0))
                .clip()
                .child(Element::clone(&panel.body))
                .put_away(*place != shown)
        });
        column()
            .place_in(&self.places.at(path))
            .expand(1)
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .clip()
            .background(theme.surface)
            .child(
                row()
                    .height(theme.control)
                    .shrink(0)
                    .width(Length::Fill(1.0))
                    .background(theme.background)
                    .role(Role::TabList)
                    .children(tabs),
            )
            .children(bodies)
    }

    fn splitter(&self, path: &[usize], axis: Axis, part: usize, at: f32) -> Element<M> {
        let theme = self.theme;
        let (layout, on_change) = (self.props.layout.clone(), self.props.on_change.clone());
        let (whole, way) = (self.places.at(path), path.to_vec());
        let to = move |fraction: f32| on_change.call(layout.resize(&way, part, fraction));
        let steer = to.clone();
        let follow = move |event: &PointerEvent| {
            let whole = whole.get();
            let fraction = match axis {
                Axis::Horizontal => (event.position.x - whole.x) / whole.width.max(1.0),
                Axis::Vertical => (event.position.y - whole.y) / whole.height.max(1.0),
            };
            (event.phase == PointerPhase::Move).then(|| to(fraction))
        };
        let (cursor, back, on) = match axis {
            Axis::Horizontal => (Cursor::ResizeColumn, Direction::Left, Direction::Right),
            Axis::Vertical => (Cursor::ResizeRow, Direction::Up, Direction::Down),
        };
        let lit = theme.accent;
        let line = match axis {
            Axis::Horizontal => column().width(SPLITTER).height(Length::Fill(1.0)),
            Axis::Vertical => column().height(SPLITTER).width(Length::Fill(1.0)),
        };
        line.key(format!("{}-line-{path:?}-{part}", self.props.name))
            .shrink(0)
            .background(theme.background)
            .hovered(|paint| Paint { background: Some(lit), ..paint })
            .focused(|paint| Paint { background: Some(theme.focus), ..paint })
            .transition(theme.ease)
            .cursor(cursor)
            .on_pointer(follow)
            .focusable(true)
            .on_nav(move |direction| {
                let by = if direction == on { NUDGE } else { -NUDGE };
                (direction == on || direction == back).then(|| steer(at + by))
            })
            .role(Role::Separator)
            .label(self.words.resize.clone())
            .value_text(format!("{:.0}%", at * 100.0))
    }

    fn part(&self, dock: &Dock, path: &[usize]) -> Element<M> {
        match dock {
            Dock::Tabs { panels, shown } => self.group(path, panels, *shown),
            Dock::Split { axis, parts } => {
                let line = match axis {
                    Axis::Horizontal => row(),
                    Axis::Vertical => column(),
                };
                let mut line =
                    line.place_in(&self.places.at(path)).expand(1).width(Length::Fill(1.0)).height(Length::Fill(1.0));
                for (place, (share, part)) in parts.iter().enumerate() {
                    if place > 0 {
                        line = line.child(self.splitter(path, *axis, place, Dock::line_at(parts, place)));
                    }
                    line = line.child(self.part(part, &[path, &[place]].concat()).expand(*share));
                }
                line
            }
        }
    }

    fn choices(&self) -> Option<Element<M>> {
        let (panel, at) = self.asked.as_ref()?;
        let layout = &self.props.layout;
        let path = layout.find(panel)?;
        let alone = layout.panels_at(&path)?.len() == 1;
        let shut = self.ask.set(None);
        let choice = |label: &str, next: Dock| MenuItem::new(label, (shut.clone(), self.change(next)));
        let mut items = Vec::new();
        for (label, side) in [
            (&self.words.split_left, Side::Left),
            (&self.words.split_right, Side::Right),
            (&self.words.split_up, Side::Top),
            (&self.words.split_down, Side::Bottom),
        ] {
            let item = choice(label, layout.place(panel, &path, side));
            items.push(if alone { item.disabled() } else { item });
        }
        items.push(MenuItem::Separator);
        for (other, panels) in layout.groups().into_iter().filter(|(other, _)| *other != path) {
            let beside = self.props.panels.iter().find(|panel| Some(&panel.id) == panels.first());
            let label = match beside {
                Some(panel) => filled(&self.words.join_named, &[&panel.title]),
                None => self.words.join_the_others.to_string(),
            };
            items.push(choice(&label, layout.place(panel, &other, Side::Among(panels.len()))));
        }
        if self.props.panels.iter().any(|other| other.id == *panel && other.closes) {
            items.push(choice(&self.words.close, layout.close(panel)));
        }
        if matches!(items.last(), Some(MenuItem::Separator)) {
            items.pop();
        }
        Some(popup(menu(&self.theme, items), Float::at(*at), shut))
    }

    fn dragging(&self) -> Option<[Element<M>; 2]> {
        let theme = self.theme;
        let held = self.held.as_ref().filter(|held| held.moving)?;
        let title = self.props.panels.iter().find(|panel| panel.id == held.panel)?.title.to_string();
        let corner = self.places.at(&[]).get();
        let target = target(&self.props.layout, &self.places, theme.control, held.at);
        let lands = target.map(|(path, side)| {
            let whole = self.places.at(&path).get();
            let rect = match side {
                Side::Among(place) => {
                    let panels = self.props.layout.panels_at(&path).unwrap_or_default();
                    let next = panels.get(place).map(|panel| self.places.tab(panel).get().x);
                    let last = panels.last().map(|panel| self.places.tab(panel).get().right());
                    let x = next.or(last).unwrap_or(whole.x);
                    let over_tabs = held.at.y < whole.y + theme.control;
                    if over_tabs { Rect::new(x - 1.0, whole.y, 3.0, theme.control) } else { whole }
                }
                side => landing(whole, side),
            };
            (rect, matches!(side, Side::Among(_)) && rect.width < 4.0)
        });
        let (rect, thin) = lands.unwrap_or((Rect::default(), false));
        let mark = column()
            .absolute()
            .margin(Insets { left: rect.x - corner.x, top: rect.y - corner.y, ..Insets::ZERO })
            .size(rect.width, rect.height)
            .paint(Paint {
                background: Some(theme.accent.with_alpha(if thin { 1.0 } else { 0.22 })),
                border: Some(Border { width: 1.0, colors: Sides::all(theme.accent) }),
                ..Paint::default()
            })
            .decorative();
        let name = row()
            .float(Float::at(held.at + Point::new(14.0, 12.0)))
            .pad_xy(10, 6)
            .paint(theme.boxed(theme.raised, theme.accent))
            .decorative()
            .child(text(title).font_size(theme.text_size - 1.0).color(theme.text));
        Some([mark, name])
    }
}

type Followed<M> = (Option<guipui::component::Update>, Option<guipui::component::Action<M>>);

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &DockProps<M>) -> Element<M> {
    let theme = theme(cx);
    let words = words(cx);
    let places = cx.memo("places", (), Places::default);
    let opened = cx.memo("opened", (), Opened::default).with(&props.layout);
    let held = cx.state("held", || None::<Held>);
    let asked = cx.state("asked", || None::<(Arc<str>, Point)>);
    let shown = Shown {
        props: props.clone(),
        theme,
        words,
        places,
        opened,
        held: held.get().clone(),
        hold: held.setter(),
        asked: asked.get().clone(),
        ask: asked.setter(),
    };
    let whole = stack()
        .key(&*props.name)
        .expand(1)
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .child(shown.part(&props.layout, &[]))
        .children(shown.dragging().into_iter().flatten())
        .child(shown.choices());
    match held.get() {
        Some(_) => whole.on_back(held.set(None)),
        None => whole,
    }
}

/// Panels in the arrangement they're in, with tabs to drag and edges to resize.
pub fn dock<M: Clone + Send + Sync + 'static>(props: DockProps<M>) -> Element<M> {
    component(render::<M>, props)
}

#[cfg(test)]
mod tests {
    use guipui::geometry::Axis;

    use super::{Dock, Side};

    fn two() -> Dock {
        Dock::row([(1.0, Dock::tabs(["files", "search"])), (3.0, Dock::tabs(["code"]))])
    }

    #[test]
    fn a_tab_put_at_a_side_makes_a_panel_there() {
        let below = two().place("search", &[1], Side::Bottom);
        let right = Dock::column([(1.0, Dock::tabs(["code"])), (1.0, Dock::tabs(["search"]))]);
        assert_eq!(below, Dock::row([(1.0, Dock::tabs(["files"])), (3.0, right)]));
        let beside = two().place("search", &[1], Side::Right);
        let Dock::Split { axis: Axis::Horizontal, parts } = &beside else { panic!("{beside:?}") };
        assert_eq!(parts.iter().map(|(share, _)| *share).collect::<Vec<_>>(), [1.0, 1.5, 1.5], "one row of three");
    }

    #[test]
    fn the_last_tab_out_takes_its_panel_with_it() {
        let joined = two().place("code", &[0], Side::Among(1));
        let Dock::Tabs { panels, shown } = &joined else { panic!("{joined:?}") };
        assert_eq!(
            (panels.iter().map(|panel| &**panel).collect::<Vec<_>>(), *shown),
            (vec!["files", "code", "search"], 1)
        );
        assert_eq!(two().place("code", &[1], Side::Left), two(), "beside itself is where it is");
        assert_eq!(two().close("code"), Dock::tabs(["files", "search"]));
        assert_eq!(Dock::tabs(["only"]).close("only").groups()[0].1.len(), 0);
    }

    #[test]
    fn tabs_change_places_and_the_one_shown_stays_so() {
        let three = Dock::tabs(["one", "two", "three"]);
        assert_eq!(three.place("one", &[], Side::Among(3)), Dock::tabs(["two", "three", "one"]).show("one"));
        assert_eq!(three.show("three").close("one"), Dock::tabs(["two", "three"]).show("three"));
        assert_eq!(three.show("three").close("three"), Dock::tabs(["one", "two"]).show("two"));
    }

    #[test]
    fn a_line_moves_between_its_neighbours() {
        let three = Dock::row(["one", "two", "three"].map(|panel| (1.0, Dock::tabs([panel]))));
        let shares = |dock: Dock| match dock {
            Dock::Split { parts, .. } => parts.iter().map(|(share, _)| (share * 100.0).round()).collect::<Vec<_>>(),
            Dock::Tabs { .. } => Vec::new(),
        };
        assert_eq!(shares(three.resize(&[], 1, 0.5)), [150.0, 50.0, 100.0]);
        assert_eq!(shares(three.resize(&[], 2, 0.0)), [100.0, 18.0, 182.0]);
        assert_eq!(three.resize(&[0], 1, 0.5), three);
    }
}
