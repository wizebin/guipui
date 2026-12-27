use std::sync::Arc;

use guipui::component::{Callback, Cx};
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;
use guipui_widgets::tree::{Branch, TreeProps, tree};

use crate::app::Msg;

fn garden() -> Vec<Branch> {
    let beds = vec![
        Branch::holding("Herbs", vec![Branch::leaf("Basil"), Branch::leaf("Mint"), Branch::leaf("Thyme")]),
        Branch::holding("Vegetables", vec![Branch::leaf("Beans"), Branch::leaf("Squash")]),
    ];
    vec![Branch::holding("Garden", beds), Branch::leaf("Pond"), Branch::leaf("Compost")]
}

fn name_at(branches: &[Branch], path: &[usize]) -> Option<String> {
    let (first, rest) = path.split_first()?;
    let branch = branches.get(*first)?;
    if rest.is_empty() { Some(branch.label.to_string()) } else { name_at(&branch.inside, rest) }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let picked = cx.state("picked", || None::<String>);
    let branches = cx.memo("branches", (), || Arc::new(garden()));
    let on_pick = Callback::with((picked.setter(), branches.clone()), |(picked, branches), path: Vec<usize>| {
        picked.set(name_at(branches, &path))
    });
    let said = picked.get().clone().unwrap_or_else(|| "nothing".to_owned());
    rsx! {
        <column gap=10 max_width=320>
            {tree(TreeProps { name: "garden", branches, opened: vec![vec![0], vec![0, 0]], on_pick })}
            <text key="said" font_size={theme.text_size} color={theme.muted}>"Picked "{said}</text>
        </column>
    }
}
