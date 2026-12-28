//! Branches that open and close.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, Function, Setter, component};
use guipui::element::{Element, column, row, text};
use guipui::event::{Direction, ItemOver};
use guipui::geometry::{Axis, Insets};
use guipui::paint::{Paint, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};

use crate::icons::chevron;
use crate::theme::{Theme, theme};

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub label: Arc<str>,
    pub inside: Vec<Branch>,
}

impl Branch {
    /// One with nothing inside it.
    pub fn leaf(label: impl Into<Arc<str>>) -> Branch {
        Branch { label: label.into(), inside: Vec::new() }
    }

    pub fn holding(label: impl Into<Arc<str>>, inside: Vec<Branch>) -> Branch {
        Branch { label: label.into(), inside }
    }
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
pub struct Move {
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

impl Move {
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
    pub name: Arc<str>,
    pub branches: Arc<Vec<Branch>>,
    /// By their places at first. Give the tree another `name` or key when branches are added or moved, as what's open is
    /// remembered by place too.
    pub opened: Vec<Vec<usize>>,
    pub on_pick: Callback<Vec<usize>, M>,
    /// The one that's lit.
    pub selected: Option<Vec<usize>>,
    /// Pressing a branch with others inside picks it as well, and only its arrow opens it. Without this the whole line
    /// opens it.
    pub picks_all: bool,
    /// Goes at the end of a branch's line: a count, or a button.
    pub aside: Option<Function<Vec<usize>, Option<Element<M>>>>,
    /// Lets branches be dragged about. The application moves them.
    pub on_move: Option<Callback<Move, M>>,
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
            opened: Vec::new(),
            on_pick,
            selected: None,
            picks_all: false,
            aside: None,
            on_move: None,
        }
    }
}

impl<M> Clone for TreeProps<M> {
    fn clone(&self) -> TreeProps<M> {
        TreeProps {
            name: self.name.clone(),
            branches: self.branches.clone(),
            opened: self.opened.clone(),
            on_pick: self.on_pick.clone(),
            selected: self.selected.clone(),
            picks_all: self.picks_all,
            aside: self.aside.clone(),
            on_move: self.on_move.clone(),
        }
    }
}

impl<M> PartialEq for TreeProps<M> {
    fn eq(&self, other: &TreeProps<M>) -> bool {
        self.name == other.name
            && Arc::ptr_eq(&self.branches, &other.branches)
            && self.opened == other.opened
            && self.on_pick == other.on_pick
            && self.selected == other.selected
            && self.picks_all == other.picks_all
            && self.aside == other.aside
            && self.on_move == other.on_move
    }
}

fn written(path: &[usize]) -> String {
    path.iter().map(usize::to_string).collect::<Vec<_>>().join("-")
}

/// Where an item dragged over the line at `to` would go. None if it isn't of this tree, or would go into itself.
fn landing(name: &str, over: &ItemOver, to: &[usize]) -> Option<Move> {
    let path = over.item.strip_prefix(name)?.strip_prefix('-')?;
    let from: Vec<usize> = path.split('-').map(|place| place.parse().ok()).collect::<Option<_>>()?;
    let spot = match over.along(Axis::Vertical) {
        along if along < 0.3 => Spot::Before,
        along if along > 0.7 => Spot::After,
        _ => Spot::Inside,
    };
    (!to.starts_with(&from)).then(|| Move { from, to: to.to_vec(), spot })
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &TreeProps<M>) -> Element<M> {
    let theme = theme(cx);
    let opened = cx.state("opened", || props.opened.clone());
    let set = opened.setter();
    let landing_on = cx.state("landing on", || None::<(Vec<usize>, Spot)>);
    let mut lines: Vec<Element<M>> = Vec::new();
    let mut waiting: Vec<(Vec<usize>, usize, &Branch)> = props
        .branches
        .iter()
        .enumerate()
        .rev()
        .map(|(place, branch)| (vec![place], props.branches.len(), branch))
        .collect();
    while let Some((path, siblings, branch)) = waiting.pop() {
        let holds = !branch.inside.is_empty();
        let open = holds && opened.get().contains(&path);
        let depth = path.len() - 1;
        let lit = theme.raised;
        let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
        let name = format!("{}-{}", props.name, written(&path));
        let selected = props.selected.as_ref() == Some(&path);
        let (toggled, shut, spread) = (path.clone(), path.clone(), path.clone());
        let toggle = set.update(move |opened| match opened.iter().position(|other| *other == toggled) {
            Some(at) => drop(opened.remove(at)),
            None => opened.push(toggled.clone()),
        });
        let marker = match holds {
            true if props.picks_all => {
                let arrow = chevron(12.0, theme.muted)
                    .transform(Transform { rotate: turn, ..Transform::default() })
                    .decorative();
                let around = row().key(format!("{name}-fold")).size(20, 24).margin(Insets {
                    left: -4.0,
                    right: -4.0,
                    ..Insets::ZERO
                });
                around.align(Align::Center).justify(Justify::Center).on_press(toggle.clone()).child(arrow).decorative()
            }
            true => {
                chevron(12.0, theme.muted).transform(Transform { rotate: turn, ..Transform::default() }).decorative()
            }
            false => column().size(12, 12).decorative(),
        };
        let steer = move |direction: Direction| match (direction, holds, open) {
            (Direction::Left, true, true) => {
                let shut = shut.clone();
                Some(set.update(move |opened| opened.retain(|other| *other != shut)))
            }
            (Direction::Right, true, false) => {
                let spread = spread.clone();
                Some(set.update(move |opened| opened.push(spread.clone())))
            }
            _ => None,
        };
        let line = row()
            .key(name.clone())
            .height(28)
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
            .position(path[depth] + 1, siblings)
            .on_nav(steer)
            .hint(branch.label.clone())
            .child(marker)
            .child(
                text(branch.label.to_string())
                    .font_size(theme.text_size - 1.0)
                    .color(theme.text)
                    .truncate_middle()
                    .expand(1),
            );
        let line = line.child(props.aside.as_ref().and_then(|aside| aside.call(path.clone())));
        let line = if holds { line.expanded(open) } else { line };
        let line = if props.selected.is_some() { line.selected(selected) } else { line };
        let line = match holds && !props.picks_all {
            true => line.on_press(toggle),
            false => line.on_press(props.on_pick.call(path.clone())),
        };
        lines.push(match &props.on_move {
            Some(on_move) => {
                let spot = landing_on.get().as_ref().filter(|(at, _)| *at == path).map(|(_, spot)| *spot);
                let (branches, on_move) = (props.branches.clone(), on_move.clone());
                let moved = Callback::new(move |moved: Move| {
                    let (kept, following) = (branches.clone(), moved.clone());
                    let stays_open = set.update(move |opened| {
                        opened.iter_mut().for_each(|path| *path = following.follow(&kept, path));
                    });
                    (stays_open, on_move.call(moved))
                });
                moved_about(line, props.name.clone(), &name, &path, landing_on.setter(), moved)
                    .child(spot.map(|spot| mark(&theme, spot)))
            }
            None => line,
        });
        if open {
            let siblings = branch.inside.len();
            let inside = branch.inside.iter().enumerate().rev();
            waiting.extend(inside.map(|(place, branch)| {
                let mut deeper = path.clone();
                deeper.push(place);
                (deeper, siblings, branch)
            }));
        }
    }
    column().role(Role::Tree).children(lines)
}

type Landing = Setter<Option<(Vec<usize>, Spot)>>;

fn moved_about<M: Clone + Send + Sync + 'static>(
    line: Element<M>,
    tree: Arc<str>,
    name: &str,
    path: &[usize],
    landing_on: Landing,
    on_move: Callback<Move, M>,
) -> Element<M> {
    let (over, to, within) = (path.to_vec(), path.to_vec(), tree.clone());
    line.drag_item(name)
        .on_item_over(move |item: Option<&ItemOver>| {
            let landed = item.and_then(|item| landing(&within, item, &over));
            landing_on.set(landed.map(|landed| (landed.to, landed.spot)))
        })
        .on_item_drop(move |item| landing(&tree, item, &to).map(|landed| on_move.call(landed)))
}

/// Shows where a branch would land.
fn mark<M>(theme: &Theme, spot: Spot) -> Element<M> {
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
    use super::{Branch, Move, Spot};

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
            Move { from: from.to_vec(), to: to.to_vec(), spot }.apply(&mut branches);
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
                let moved = Move { from: from.clone(), to: to.clone(), spot };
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
