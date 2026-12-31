//! Branches that open and close.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Action, Callback, Cx, Function, IntoAction, Setter, component};
use guipui::element::{Element, column, list, row, text};
use guipui::event::{Direction, ItemOver};
use guipui::geometry::{Axis, Insets};
use guipui::paint::{Paint, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};

use crate::icons::chevron;
use crate::theme::{Theme, theme};

const LINE: f32 = 28.0;
/// Between the names on the way to a branch, which none should have in it.
const APART: &str = "\u{1f}";

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub label: Arc<str>,
    /// What it's known by among those beside it, if that isn't its label.
    pub key: Option<Arc<str>>,
    pub inside: Vec<Branch>,
}

impl Branch {
    /// One with nothing inside it.
    pub fn leaf(label: impl Into<Arc<str>>) -> Branch {
        Branch { label: label.into(), key: None, inside: Vec::new() }
    }

    pub fn holding(label: impl Into<Arc<str>>, inside: Vec<Branch>) -> Branch {
        Branch { label: label.into(), key: None, inside }
    }

    pub fn key(self, key: impl Into<Arc<str>>) -> Branch {
        Branch { key: Some(key.into()), ..self }
    }
}

/// What each is known by, with a number for the second of a name and those after it that no other is called.
fn names(branches: &[Branch]) -> Vec<Arc<str>> {
    let own = |branch: &'_ Branch| branch.key.as_ref().unwrap_or(&branch.label).clone();
    let taken: HashSet<Arc<str>> = branches.iter().map(own).collect();
    let mut seen: HashMap<Arc<str>, usize> = HashMap::new();
    let mut all = Vec::with_capacity(branches.len());
    for branch in branches {
        let name = own(branch);
        let count = seen.entry(name.clone()).or_default();
        *count += 1;
        let mut known = name.clone();
        while *count > 1 {
            known = format!("{name} ({count})").into();
            if !taken.contains(&known) {
                break;
            }
            *count += 1;
        }
        all.push(known);
    }
    all
}

/// The names on the way to a branch, joined.
fn named(branches: &[Branch], path: &[usize]) -> Option<String> {
    let (mut all, mut way) = (branches, Vec::new());
    for place in path {
        way.push(names(all).get(*place)?.to_string());
        all = &all[*place].inside;
    }
    Some(way.join(APART))
}

/// Where the branch with these names on the way to it is.
fn found(branches: &[Branch], way: &str) -> Option<Vec<usize>> {
    let (mut all, mut path) = (branches, Vec::new());
    for name in way.split(APART) {
        let place = names(all).iter().position(|known| **known == *name)?;
        path.push(place);
        all = &all[place].inside;
    }
    Some(path)
}

/// Where a branch was let go of, beside or in another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Before,
    Inside,
    After,
}

/// Both are places among the branches as they were before the move.
#[derive(Clone, Debug, PartialEq)]
pub struct BranchMoved {
    pub from: Vec<usize>,
    pub to: Vec<usize>,
    pub spot: Spot,
}

fn inside_of<'a>(branches: &'a [Branch], path: &[usize]) -> &'a [Branch] {
    path.iter().fold(branches, |branches, place| branches.get(*place).map_or(&[], |branch| &branch.inside))
}

/// Where a place is once the branch at `gone` has been taken out.
fn without(path: &[usize], gone: &[usize]) -> Vec<usize> {
    let mut path = path.to_vec();
    if let Some((last, above)) = gone.split_last()
        && path.len() > above.len()
        && path.starts_with(above)
        && path[above.len()] > *last
    {
        path[above.len()] -= 1;
    }
    path
}

impl BranchMoved {
    /// Where the branch is afterwards. One that's moved inside another goes last there.
    pub fn lands(&self, branches: &[Branch]) -> Vec<usize> {
        let mut to = without(&self.to, &self.from);
        match self.spot {
            Spot::Before => {}
            Spot::After => to.last_mut().into_iter().for_each(|place| *place += 1),
            Spot::Inside => {
                let was_there = self.from.split_last().is_some_and(|(_, above)| above == self.to);
                to.push(inside_of(branches, &self.to).len() - usize::from(was_there));
            }
        }
        to
    }

    /// Where any other place is afterwards, given the branches as they were, as for the one that's selected.
    pub fn follow(&self, branches: &[Branch], path: &[usize]) -> Vec<usize> {
        let lands = self.lands(branches);
        if let Some(rest) = path.strip_prefix(&*self.from) {
            return [&lands, rest].concat();
        }
        let mut path = without(path, &self.from);
        if let Some((last, above)) = lands.split_last()
            && path.len() > above.len()
            && path.starts_with(above)
            && path[above.len()] >= *last
        {
            path[above.len()] += 1;
        }
        path
    }

    /// Does it.
    pub fn apply(&self, branches: &mut Vec<Branch>) {
        let lands = self.lands(branches);
        let Some(branch) = holder(branches, &self.from).and_then(|(all, at)| (at < all.len()).then(|| all.remove(at)))
        else {
            return;
        };
        if let Some((all, at)) = holder(branches, &lands) {
            all.insert(at.min(all.len()), branch);
        }
    }
}

fn holder<'a>(branches: &'a mut Vec<Branch>, path: &[usize]) -> Option<(&'a mut Vec<Branch>, usize)> {
    let (last, above) = path.split_last()?;
    let mut all = branches;
    for place in above {
        all = &mut all.get_mut(*place)?.inside;
    }
    Some((all, *last))
}

/// Begin with `TreeProps::new`, and change what should be different.
pub struct TreeProps<M> {
    /// Each line's key is this and the names on the way to it, as in "files-src-main.rs".
    pub name: Arc<str>,
    pub branches: Arc<Vec<Branch>>,
    /// Those that are open to begin with, by their places. What's open after that is remembered by the names of the
    /// branches, so it stays so as others come and go around them. Those that come later are closed.
    pub starts_open: Vec<Vec<usize>>,
    /// All that's open, if the application says so, as for opening what a search found. Otherwise the tree remembers it.
    pub open: Option<Arc<Vec<Vec<usize>>>>,
    /// A branch that was opened, or closed.
    pub on_open: Callback<(Vec<usize>, bool), M>,
    pub on_pick: Callback<Vec<usize>, M>,
    /// The one that's lit.
    pub selected: Option<Vec<usize>>,
    /// Pressing a branch with others inside picks it as well, and only its arrow opens it. Without this the whole line
    /// opens it.
    pub picks_all: bool,
    /// Goes at the end of a branch's line: a count, or a button.
    pub aside: Option<Function<Vec<usize>, Option<Element<M>>>>,
    /// Lets branches be dragged about. The application moves them.
    pub on_move: Callback<BranchMoved, M>,
    /// Makes only the lines in view, for a tree with hundreds of them, and scrolls them in the room it's given. Without this
    /// it's as tall as they are.
    pub scrolls: bool,
}

impl<M> TreeProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        branches: Arc<Vec<Branch>>,
        on_pick: Callback<Vec<usize>, M>,
    ) -> TreeProps<M> {
        TreeProps {
            name: name.into(),
            branches,
            starts_open: Vec::new(),
            open: None,
            on_open: Callback::Nothing,
            on_pick,
            selected: None,
            picks_all: false,
            aside: None,
            on_move: Callback::Nothing,
            scrolls: false,
        }
    }

    /// Which line a branch is on, for `Ui::scroll_to_row` in a tree that `scrolls`. It goes by what `open` or else `starts_open`
    /// says, and there's none for a branch in one that's closed.
    pub fn line_of(&self, path: &[usize]) -> Option<usize> {
        let open = ways(&self.branches, self.open.as_deref().unwrap_or(&self.starts_open));
        lines(&self.branches, &open).iter().position(|line| line.path == path)
    }
}

impl<M> Clone for TreeProps<M> {
    fn clone(&self) -> TreeProps<M> {
        TreeProps {
            name: self.name.clone(),
            branches: self.branches.clone(),
            starts_open: self.starts_open.clone(),
            open: self.open.clone(),
            on_open: self.on_open.clone(),
            on_pick: self.on_pick.clone(),
            selected: self.selected.clone(),
            picks_all: self.picks_all,
            aside: self.aside.clone(),
            on_move: self.on_move.clone(),
            scrolls: self.scrolls,
        }
    }
}

impl<M> PartialEq for TreeProps<M> {
    fn eq(&self, other: &TreeProps<M>) -> bool {
        self.name == other.name
            && Arc::ptr_eq(&self.branches, &other.branches)
            && self.starts_open == other.starts_open
            && self.open == other.open
            && self.on_open == other.on_open
            && self.on_pick == other.on_pick
            && self.selected == other.selected
            && self.picks_all == other.picks_all
            && self.aside == other.aside
            && self.on_move == other.on_move
            && self.scrolls == other.scrolls
    }
}

fn is_of(name: &str, over: &ItemOver) -> bool {
    over.item.split_once(APART).is_some_and(|(tree, _)| tree == name)
}

/// Where an item dragged over the line at `to` would go. None if it isn't of this tree, or would go into itself.
fn landing(name: &str, branches: &[Branch], over: &ItemOver, to: &[usize]) -> Option<BranchMoved> {
    let (_, way) = over.item.split_once(APART).filter(|_| is_of(name, over))?;
    let from = found(branches, way)?;
    let spot = match over.along(Axis::Vertical) {
        along if along < 0.3 => Spot::Before,
        along if along > 0.7 => Spot::After,
        _ => Spot::Inside,
    };
    (!to.starts_with(&from)).then(|| BranchMoved { from, to: to.to_vec(), spot })
}

struct Line {
    path: Vec<usize>,
    /// The names on the way to it.
    way: String,
    label: Arc<str>,
    siblings: usize,
    holds: bool,
    open: bool,
}

/// Every branch that isn't in a closed one, in order.
fn ways(branches: &[Branch], paths: &[Vec<usize>]) -> HashSet<String> {
    paths.iter().filter_map(|path| named(branches, path)).collect()
}

fn lines(branches: &[Branch], opened: &HashSet<String>) -> Vec<Line> {
    let mut lines = Vec::new();
    lines_in(branches, &[], "", opened, &mut lines);
    lines
}

fn lines_in(branches: &[Branch], above: &[usize], way: &str, opened: &HashSet<String>, lines: &mut Vec<Line>) {
    for (place, (branch, name)) in branches.iter().zip(names(branches)).enumerate() {
        let way = if above.is_empty() { name.to_string() } else { format!("{way}{APART}{name}") };
        let holds = !branch.inside.is_empty();
        let open = holds && opened.contains(&way);
        let path = [above, &[place]].concat();
        lines.push(Line {
            path: path.clone(),
            way: way.clone(),
            label: branch.label.clone(),
            siblings: branches.len(),
            holds,
            open,
        });
        if open {
            lines_in(&branch.inside, &path, &way, opened, lines);
        }
    }
}

/// What's open once a branch has moved, which it and all that's in it go with.
fn follow(opened: &mut HashSet<String>, branches: &[Branch], moved: &BranchMoved) {
    let Some(from) = named(branches, &moved.from) else { return };
    let mut after = branches.to_vec();
    moved.apply(&mut after);
    let Some(to) = named(&after, &moved.lands(branches)) else { return };
    let inside = format!("{from}{APART}");
    *opened = std::mem::take(opened)
        .into_iter()
        .map(|way| match way.strip_prefix(&inside) {
            Some(rest) => format!("{to}{APART}{rest}"),
            None if way == from => to.clone(),
            None => way,
        })
        .collect();
}

struct Shown<M> {
    props: TreeProps<M>,
    theme: Theme,
    lines: Vec<Line>,
    landing: Option<(Vec<usize>, Spot)>,
    set: Setter<HashSet<String>>,
    land: Landing,
}

impl<M: Clone + Send + Sync + 'static> Shown<M> {
    fn line(&self, place: usize) -> Element<M> {
        let (theme, props, set) = (self.theme, &self.props, self.set);
        let Line { path, way, label, siblings, holds, open } = &self.lines[place];
        let (holds, open, depth) = (*holds, *open, path.len() - 1);
        let lit = theme.raised;
        let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
        let name = format!("{}-{}", props.name, way.replace(APART, "-"));
        let selected = props.selected.as_ref() == Some(path);
        let (toggled, shut, spread) = (way.clone(), way.clone(), way.clone());
        let toggle = set.update(move |opened| {
            if !opened.remove(&toggled) {
                opened.insert(toggled.clone());
            }
        });
        let told = props.on_open.call((path.clone(), !open));
        let toggle: Action<M> = (toggle, told.clone()).into_action();
        let arrow = || chevron(12.0, theme.muted).transform(Transform { rotate: turn, ..Transform::default() });
        let marker = match holds {
            true if props.picks_all => {
                let around = row().key(format!("{name}-fold")).size(20, 24).margin(Insets {
                    left: -4.0,
                    right: -4.0,
                    ..Insets::ZERO
                });
                let around = around.align(Align::Center).justify(Justify::Center).on_press(toggle.clone());
                around.child(arrow().decorative()).decorative()
            }
            true => arrow().decorative(),
            false => column().size(12, 12).decorative(),
        };
        let steer = move |direction: Direction| match (direction, holds, open) {
            (Direction::Left, true, true) => {
                let shut = shut.clone();
                let update = set.update(move |opened| {
                    opened.remove(&shut);
                });
                Some((update, told.clone()))
            }
            (Direction::Right, true, false) => {
                let spread = spread.clone();
                let update = set.update(move |opened| {
                    opened.insert(spread.clone());
                });
                Some((update, told.clone()))
            }
            _ => None,
        };
        let line = row()
            .key(name)
            .height(LINE)
            .gap(6)
            .padding(Insets { left: 8.0 + depth as f32 * 18.0, right: 8.0, ..Insets::ZERO })
            .paint(Paint { background: selected.then(|| theme.accent.with_alpha(0.22)), ..theme.ready(theme.radius) })
            .align(Align::Center)
            .hovered(|paint| Paint { background: Some(lit), ..paint })
            .focused(|paint| theme.focused(paint))
            .cursor(Cursor::Pointer)
            .focusable(true)
            .role(Role::TreeItem)
            .level(depth + 1)
            .position(path[depth] + 1, *siblings)
            .on_nav(steer)
            .hint(label.clone())
            .child(marker)
            .child(
                text(label.to_string()).font_size(theme.text_size - 1.0).color(theme.text).truncate_middle().expand(1),
            );
        let line = line.child(props.aside.as_ref().and_then(|aside| aside.call(path.clone())));
        let line = if holds { line.expanded(open) } else { line };
        let line = if props.selected.is_some() { line.selected(selected) } else { line };
        let line = match holds && !props.picks_all {
            true => line.on_press(toggle),
            false => line.on_press(props.on_pick.call(path.clone())),
        };
        if props.on_move.is_nothing() {
            return line;
        }
        let spot = self.landing.as_ref().filter(|(at, _)| at == path).map(|(_, spot)| *spot);
        let (branches, on_move) = (props.branches.clone(), props.on_move.clone());
        let moved = Callback::new(move |moved: BranchMoved| {
            let (kept, following) = (branches.clone(), moved.clone());
            let stays_open = set.update(move |opened| follow(opened, &kept, &following));
            (stays_open, on_move.call(moved))
        });
        let line = line.drag_item(format!("{}{APART}{way}", props.name));
        moved_about(line, props, path, self.land, moved).child(spot.map(|spot| mark(&theme, spot)))
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &TreeProps<M>) -> Element<M> {
    let theme = theme(cx);
    let opened = cx.state("opened", || ways(&props.branches, &props.starts_open));
    let given = props.open.as_ref().map(|open| ways(&props.branches, open));
    let landing = cx.state("landing on", || None::<(Vec<usize>, Spot)>);
    let shown = Shown {
        props: props.clone(),
        theme,
        lines: lines(&props.branches, given.as_ref().unwrap_or(opened.get())),
        landing: landing.get().clone(),
        set: opened.setter(),
        land: landing.setter(),
    };
    let count = shown.lines.len();
    match props.scrolls {
        true => list(count, LINE, move |place| shown.line(place)).fill(),
        false => column().children((0..count).map(|place| shown.line(place))),
    }
    .key(&*props.name)
    .role(Role::Tree)
}

type Landing = Setter<Option<(Vec<usize>, Spot)>>;

fn moved_about<M: Clone + Send + Sync + 'static>(
    line: Element<M>,
    props: &TreeProps<M>,
    path: &[usize],
    landing_on: Landing,
    on_move: Callback<BranchMoved, M>,
) -> Element<M> {
    let (over, to) = (path.to_vec(), path.to_vec());
    let (tree, within) = (props.name.clone(), props.name.clone());
    let (branches, all) = (props.branches.clone(), props.branches.clone());
    line.on_item_over(move |item: Option<&ItemOver>| {
        let landed = item.and_then(|item| landing(&within, &all, item, &over));
        let landed = landed.map(|landed| (landed.to, landed.spot));
        item.is_none_or(|item| is_of(&within, item)).then(|| landing_on.set(landed))
    })
    .on_item_drop(move |item| {
        let landed = landing(&tree, &branches, item, &to).map_or(Action::Heard, |landed| on_move.call(landed));
        is_of(&tree, item).then_some(landed)
    })
}

/// Shows where a branch would land.
fn mark<M: Clone>(theme: &Theme, spot: Spot) -> Element<M> {
    let bar = || row().absolute().height(2).radius(1).width(Length::Fill(1.0)).background(theme.focus);
    match spot {
        Spot::Before => bar().align_y(Align::Start),
        Spot::After => bar().align_y(Align::End),
        Spot::Inside => row().absolute().fill().radius(theme.radius).border(2, theme.focus),
    }
}

/// Left and right close and open a branch from the keyboard.
pub fn tree<M: Clone + Send + Sync + 'static>(props: TreeProps<M>) -> Element<M> {
    component(render::<M>, props)
}

#[cfg(test)]
mod tests {
    use super::{Branch, BranchMoved, Spot};

    /// Letters, with what's inside each in brackets.
    fn read(words: &str) -> Vec<Branch> {
        let mut levels = vec![Vec::new()];
        for letter in words.chars() {
            match letter {
                '(' => levels.push(Vec::new()),
                ')' => {
                    let inside = levels.pop().unwrap();
                    levels.last_mut().unwrap().last_mut().map(|branch: &mut Branch| branch.inside = inside).unwrap();
                }
                name => levels.last_mut().unwrap().push(Branch::leaf(name.to_string())),
            }
        }
        levels.pop().unwrap()
    }

    fn write(branches: &[Branch]) -> String {
        let one = |branch: &Branch| match branch.inside.is_empty() {
            true => branch.label.to_string(),
            false => format!("{}({})", branch.label, write(&branch.inside)),
        };
        branches.iter().map(one).collect()
    }

    fn paths(branches: &[Branch], above: &[usize]) -> Vec<(String, Vec<usize>)> {
        let mut found = Vec::new();
        for (place, branch) in branches.iter().enumerate() {
            let path = [above, &[place]].concat();
            found.extend(paths(&branch.inside, &path));
            found.push((branch.label.to_string(), path));
        }
        found
    }

    #[test]
    fn a_branch_goes_before_inside_or_after_another() {
        let moved = |from: &[usize], to: &[usize], spot: Spot| {
            let mut branches = read("a(bc)d(e)f");
            BranchMoved { from: from.to_vec(), to: to.to_vec(), spot }.apply(&mut branches);
            write(&branches)
        };
        assert_eq!(moved(&[2], &[0, 0], Spot::Before), "a(fbc)d(e)");
        assert_eq!(moved(&[0, 0], &[0, 1], Spot::After), "a(cb)d(e)f");
        assert_eq!(moved(&[0], &[1], Spot::Inside), "d(ea(bc))f");
        assert_eq!(moved(&[0, 0], &[0], Spot::Inside), "a(cb)d(e)f");
        assert_eq!(moved(&[1, 0], &[2], Spot::Inside), "a(bc)df(e)");
    }

    #[test]
    fn every_place_is_followed_through_every_move() {
        let before = read("a(bc(d))e(f(g)h)i");
        let places = paths(&before, &[]);
        for (from, to) in places.iter().flat_map(|(_, from)| places.iter().map(move |(_, to)| (from, to))) {
            if to.starts_with(from) {
                continue;
            }
            for spot in [Spot::Before, Spot::Inside, Spot::After] {
                let moved = BranchMoved { from: from.clone(), to: to.clone(), spot };
                let mut after = before.clone();
                moved.apply(&mut after);
                let mut expected = paths(&after, &[]);
                let mut followed: Vec<(String, Vec<usize>)> =
                    places.iter().map(|(name, path)| (name.clone(), moved.follow(&before, path))).collect();
                expected.sort();
                followed.sort();
                assert_eq!(followed, expected, "{moved:?}");
            }
        }
    }
}
