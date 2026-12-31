//! Rows that are put in order by dragging them, or from the keyboard.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Action, Callback, Cx, Function, bring_into_view, component, scroll_to_row};
use guipui::element::{Element, column, list, row, uneven_list};
use guipui::event::{ItemOver, Key, Shortcut};
use guipui::geometry::Insets;
use guipui::style::{Align, Length};

use crate::theme::{Theme, theme};
use crate::words::words;

/// Between the parts of what a dragged row is called, which no name should have in it.
const BETWEEN: char = '\u{1f}';
const MARK: f32 = 2.0;
const EMPTY: f32 = 32.0;

/// A row of a `reorder` or a column of a `table` that was moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub key: Arc<str>,
    /// The `name` of the list or table it was in, which is another list if they share a `group`.
    pub from_list: Arc<str>,
    pub from: usize,
    /// Where it goes once it has been taken out of where it was.
    pub to: usize,
}

impl Moved {
    /// Moves it within one list. For two, take it out of the one it was in and put it into the other at `to`. Find it there
    /// by its `key` if rows can come or go while it's dragged, as `from` is where it was as that began.
    pub fn apply<T>(&self, items: &mut Vec<T>) {
        if self.from < items.len() && self.to < items.len() {
            let item = items.remove(self.from);
            items.insert(self.to, item);
        }
    }
}

/// How tall rows are. All but `Fitted` are for long lists: only the rows in view are made, and the list scrolls and fills
/// what it's in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Heights {
    /// Each as tall as what's in it, and all of them are made.
    #[default]
    Fitted,
    /// Every row is this tall.
    Each(f32),
    /// Each as tall as what's in it, which is about this.
    About(f32),
}

/// Begin with `ReorderProps::new`, and change what should be different.
pub struct ReorderProps<M> {
    pub name: Arc<str>,
    /// One for each row, by which it's known wherever it goes.
    pub keys: Arc<[Arc<str>]>,
    /// Makes the row at a place.
    pub row: Function<usize, Element<M>>,
    /// Told by the list a row lands in. The application moves it.
    pub on_move: Callback<Moved, M>,
    /// Rows can be dragged between lists with the same one.
    pub group: Arc<str>,
    pub gap: f32,
    pub heights: Heights,
}

impl<M> ReorderProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        keys: impl Into<Arc<[Arc<str>]>>,
        row: Function<usize, Element<M>>,
        on_move: Callback<Moved, M>,
    ) -> ReorderProps<M> {
        let name = name.into();
        ReorderProps {
            group: name.clone(),
            name,
            keys: keys.into(),
            row,
            on_move,
            gap: 6.0,
            heights: Heights::default(),
        }
    }
}

impl<M> Clone for ReorderProps<M> {
    fn clone(&self) -> ReorderProps<M> {
        ReorderProps {
            name: self.name.clone(),
            keys: self.keys.clone(),
            row: self.row.clone(),
            on_move: self.on_move.clone(),
            group: self.group.clone(),
            gap: self.gap,
            heights: self.heights,
        }
    }
}

impl<M> PartialEq for ReorderProps<M> {
    fn eq(&self, other: &ReorderProps<M>) -> bool {
        self.name == other.name
            && self.keys == other.keys
            && self.row == other.row
            && self.on_move == other.on_move
            && self.group == other.group
            && self.gap == other.gap
            && self.heights == other.heights
    }
}

impl<M> ReorderProps<M> {
    fn above(&self, place: usize) -> f32 {
        if place == 0 { 0.0 } else { self.gap }
    }

    fn item(&self, place: usize) -> String {
        let (group, name, key) = (&self.group, &self.name, &self.keys[place]);
        format!("{group}{BETWEEN}{name}{BETWEEN}{place}{BETWEEN}{key}")
    }

    /// What would come of dropping an item before the row at `before`. None if it isn't of this group, or would stay.
    fn landing(&self, item: &str, before: usize) -> Option<Moved> {
        let mut parts = item.splitn(4, BETWEEN);
        let (group, list, from, key) = (parts.next()?, parts.next()?, parts.next()?.parse().ok()?, parts.next()?);
        if *group != *self.group {
            return None;
        }
        let own = *list == *self.name;
        let from = if own { self.keys.iter().position(|other| **other == *key)? } else { from };
        let to = if own && before > from { before - 1 } else { before };
        (!own || to != from).then(|| Moved { key: key.into(), from_list: list.into(), from, to })
    }

    fn holds(&self, item: &str) -> bool {
        item.split_once(BETWEEN).is_some_and(|(group, _)| *group == *self.group)
    }

    fn before(&self, place: usize, over: &ItemOver) -> usize {
        let above = self.above(place);
        let middle = above + (over.size.height - above) * 0.5;
        if over.position.y < middle { place } else { place + 1 }
    }
}

fn mark<M: Clone>(theme: &Theme) -> Element<M> {
    row().absolute().height(MARK).radius(MARK * 0.5).width(Length::Fill(1.0)).background(theme.focus).decorative()
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &ReorderProps<M>) -> Element<M> {
    let theme = theme(cx);
    let words = words(cx);
    let landing = cx.state("landing", || None::<usize>);
    let focused = cx.state("focused", || None::<Arc<str>>);
    let (land, focus) = (landing.setter(), focused.setter());
    let (lands, count) = (*landing.get(), props.keys.len());
    let props = Arc::new(props.clone());

    let over = {
        let props = props.clone();
        move |item: Option<&ItemOver>, before: &dyn Fn(&ItemOver) -> usize| {
            let before = item.map(|over| (over, before(over)));
            let lands = before.filter(|(over, before)| props.landing(&over.item, *before).is_some());
            item.is_none_or(|over| props.holds(&over.item)).then(|| land.set(lands.map(|(_, at)| at)))
        }
    };
    let dropped = {
        let props = props.clone();
        move |over: &ItemOver, before: usize| {
            let moved = props.landing(&over.item, before);
            props.holds(&over.item).then(|| moved.map_or(Action::Heard, |moved| props.on_move.call(moved)))
        }
    };

    let build = {
        let (props, over, dropped) = (props.clone(), over.clone(), dropped.clone());
        move |place: usize| {
            let key = props.keys[place].clone();
            let (above, last) = (props.above(place), place + 1 == count);
            let marked = match lands {
                Some(at) if at == place => {
                    let top = ((above - MARK) * 0.5).max(0.0);
                    Some(mark(&theme).margin(Insets { top, ..Insets::ZERO }))
                }
                Some(at) if at == count && last => Some(mark(&theme).align_y(Align::End)),
                _ => None,
            };
            let content = props.row.call(place);
            let holds = !content.is_focusable();
            let (hovering, landed) = (props.clone(), props.clone());
            let (over, dropped) = (over.clone(), dropped.clone());
            column()
                .key(format!("{}-{key}", props.name))
                .padding(Insets { top: above, ..Insets::ZERO })
                .focusable(holds)
                .focused(move |paint| if holds { theme.focused(paint) } else { paint })
                .role(Role::ListItem)
                .position(place + 1, count)
                .description(&*words.alt_arrows_move_it)
                .drag_item(props.item(place))
                .on_item_over(move |item| over(item, &|item| hovering.before(place, item)))
                .on_item_drop(move |item| dropped(item, landed.before(place, item)))
                .on_focus(move |has| {
                    let key = key.clone();
                    focus.update(move |focused| {
                        if has {
                            *focused = Some(key.clone());
                        } else if focused.as_ref() == Some(&key) {
                            *focused = None;
                        }
                    })
                })
                .child(content)
                .child(marked)
        }
    };

    let holder = match props.heights {
        // The first has no gap above it, so it's a little taller.
        Heights::Each(height) => list(count, height + props.gap, build).fill(),
        Heights::About(guess) => uneven_list(count, guess + props.gap, build).fill(),
        Heights::Fitted => column().min_height(if count == 0 { EMPTY } else { 0.0 }).children((0..count).map(build)),
    };
    let holder = holder
        .key(&*props.name)
        .role(Role::List)
        .on_item_over(move |item| over(item, &|_| count))
        .on_item_drop(move |item| dropped(item, count))
        .child((count == 0 && lands.is_some()).then(|| mark(&theme)));

    let held = focused.get().as_ref().and_then(|key| props.keys.iter().position(|other| other == key));
    let Some(from) = held else { return holder };
    let steps = [
        (Key::Up, from.checked_sub(1)),
        (Key::Down, Some(from + 1).filter(|to| *to < count)),
        (Key::Home, (from > 0).then_some(0)),
        (Key::End, (from + 1 < count).then_some(count.saturating_sub(1))),
    ];
    steps.into_iter().fold(holder, |holder, (key, to)| {
        let moved = to.map(|to| {
            let (key, from_list) = (props.keys[from].clone(), props.name.clone());
            let row = format!("{}-{key}", props.name);
            let follow = match props.heights {
                Heights::Each(_) | Heights::About(_) => scroll_to_row(&*props.name, to),
                Heights::Fitted => bring_into_view(row),
            };
            (props.on_move.call(Moved { key, from_list, from, to }), follow)
        });
        holder.shortcut(Shortcut::new(key).alt(), moved)
    })
}

/// Rows to put in order: dragged, with a line where they'd land, or moved with Alt and the arrows, Home or End while one
/// has the focus, which goes with it.
pub fn reorder<M: Clone + Send + Sync + 'static>(props: ReorderProps<M>) -> Element<M> {
    component(render::<M>, props)
}
