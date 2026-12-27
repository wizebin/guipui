use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, row, text};
use guipui::event::Direction;
use guipui::geometry::Insets;
use guipui::paint::{Paint, Transform};
use guipui::platform::Cursor;
use guipui::style::Align;

use crate::icons::chevron;
use crate::theme::theme;

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub label: Arc<str>,
    pub inside: Vec<Branch>,
}

impl Branch {
    pub fn leaf(label: impl Into<Arc<str>>) -> Branch {
        Branch { label: label.into(), inside: Vec::new() }
    }

    pub fn holding(label: impl Into<Arc<str>>, inside: Vec<Branch>) -> Branch {
        Branch { label: label.into(), inside }
    }
}

pub struct TreeProps<M> {
    pub name: &'static str,
    pub branches: Arc<Vec<Branch>>,
    /// By their places at first. Give the tree another `name` or key when branches are added or moved, as what's open is
    /// remembered by place too.
    pub opened: Vec<Vec<usize>>,
    pub on_pick: Callback<Vec<usize>, M>,
}

impl<M> Clone for TreeProps<M> {
    fn clone(&self) -> TreeProps<M> {
        TreeProps {
            name: self.name,
            branches: self.branches.clone(),
            opened: self.opened.clone(),
            on_pick: self.on_pick.clone(),
        }
    }
}

impl<M> PartialEq for TreeProps<M> {
    fn eq(&self, other: &TreeProps<M>) -> bool {
        self.name == other.name
            && Arc::ptr_eq(&self.branches, &other.branches)
            && self.opened == other.opened
            && self.on_pick == other.on_pick
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &TreeProps<M>) -> Element<M> {
    let theme = theme(cx);
    let opened = cx.state("opened", || props.opened.clone());
    let set = opened.setter();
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
        let marker = match holds {
            true => chevron(12.0, theme.muted).transform(Transform { rotate: turn, ..Transform::default() }),
            false => column().size(12, 12),
        };
        let name = path.iter().map(usize::to_string).collect::<Vec<_>>().join("-");
        let (toggled, shut, spread) = (path.clone(), path.clone(), path.clone());
        let toggle = set.update(move |opened| match opened.iter().position(|other| *other == toggled) {
            Some(at) => drop(opened.remove(at)),
            None => opened.push(toggled.clone()),
        });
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
            .key(format!("{}-{name}", props.name))
            .height(28)
            .gap(6)
            .padding(Insets { left: 8.0 + depth as f32 * 18.0, right: 8.0, ..Insets::ZERO })
            .radius(theme.radius)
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
            .child(marker.decorative())
            .child(
                text(branch.label.to_string())
                    .font_size(theme.text_size - 1.0)
                    .color(theme.text)
                    .truncate_middle()
                    .expand(1),
            );
        lines.push(match holds {
            true => line.expanded(open).on_press(toggle),
            false => line.on_press(props.on_pick.call(path.clone())),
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

pub fn tree<M: Clone + Send + Sync + 'static>(props: TreeProps<M>) -> Element<M> {
    component(render::<M>, props)
}
