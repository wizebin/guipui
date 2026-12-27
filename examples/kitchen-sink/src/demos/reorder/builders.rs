use std::sync::Arc;

use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, text};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::reorder::{ReorderProps, move_item, reorder};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let chores = cx.state("chores", || {
        ["Water the plants", "Feed the cat", "Bake some bread", "Read a chapter"].map(Arc::<str>::from).to_vec()
    });
    let order = chores.setter();
    let on_move = Callback::new(move |(from, to)| order.update(move |chores| move_item(chores, from, to)));
    let first = text(format!("First: {}", chores.get()[0]));
    column()
        .gap(12)
        .max_width(380)
        .child(reorder(ReorderProps { name: "chores", items: chores.get().clone(), on_move }))
        .child(first.key("first").font_size(theme.text_size).color(theme.muted))
}
