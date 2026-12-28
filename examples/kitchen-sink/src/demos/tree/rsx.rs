use std::sync::Arc;

use guipui::component::{Callback, Cx, Function};
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::badge::badge;
use guipui_widgets::theme::{Tint, theme};
use guipui_widgets::tree::{Branch, BranchMoved, TreeProps, tree};

use crate::app::Msg;

fn garden() -> Vec<Branch> {
    let beds = vec![
        Branch::holding("Herbs", vec![Branch::leaf("Basil"), Branch::leaf("Mint"), Branch::leaf("Thyme")]),
        Branch::holding("Vegetables", vec![Branch::leaf("Beans"), Branch::leaf("Squash")]),
    ];
    vec![Branch::holding("Garden", beds), Branch::leaf("Pond"), Branch::leaf("Compost")]
}

fn branch_at<'a>(branches: &'a [Branch], path: &[usize]) -> Option<&'a Branch> {
    let (first, rest) = path.split_first()?;
    let branch = branches.get(*first)?;
    if rest.is_empty() { Some(branch) } else { branch_at(&branch.inside, rest) }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let picked = cx.state("picked", || None::<Vec<usize>>);
    let branches = cx.state("branches", || Arc::new(garden()));
    let (pick, plant, shown) = (picked.setter(), branches.setter(), branches.get().clone());
    let aside = Function::with((shown.clone(), theme), |(branches, theme), path: Vec<usize>| {
        let inside = branch_at(branches, &path)?.inside.len();
        (inside > 0).then(|| badge(theme, inside.to_string(), Tint::Neutral))
    });
    let on_move = Callback::new(move |moved: BranchMoved| {
        let following = moved.clone();
        let planted = plant.update(move |branches| {
            let mut changed = Vec::clone(branches);
            moved.apply(&mut changed);
            *branches = Arc::new(changed);
        });
        let before = shown.clone();
        (planted, pick.update(move |picked| *picked = picked.take().map(|path| following.follow(&before, &path))))
    });
    let props = TreeProps {
        starts_open: vec![vec![0], vec![0, 0]],
        selected: picked.get().clone(),
        picks_all: true,
        aside: Some(aside),
        on_move,
        ..TreeProps::new("garden", branches.get().clone(), Callback::new(move |path| pick.set(Some(path))))
    };
    let chosen = picked.get().as_ref().and_then(|path| branch_at(branches.get(), path));
    let said = chosen.map_or_else(|| "nothing".to_owned(), |branch| branch.label.to_string());
    rsx! {
        <column gap=10 max_width=320>
            {tree(props)}
            <text key="said" font_size={theme.text_size} color={theme.muted}>"Picked "{said}</text>
        </column>
    }
}
