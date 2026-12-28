use std::sync::Arc;

use guipui::component::{Callback, Cx, Function};
use guipui::element::{Element, column, row, text};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::icons::{Icon, icon};
use guipui_widgets::reorder::{Moved, ReorderProps, reorder};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;

const LISTS: [&str; 2] = ["today", "later"];

fn chore((theme, chores): &(Theme, Vec<Arc<str>>), place: usize) -> Element<Msg> {
    let words = text(chores[place].to_string()).font_size(theme.text_size).color(theme.text);
    row()
        .height(40)
        .pad_xy(10, 0)
        .gap(8)
        .align(Align::Center)
        .paint(theme.boxed(theme.surface, theme.line))
        .child(icon(Icon::Grip, 18.0, theme.muted))
        .child(words.truncate().expand(1))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let chores = cx.state("chores", || {
        let today = ["Water the plants", "Feed the cat", "Bake some bread", "Read a chapter"];
        [today.map(Arc::<str>::from).to_vec(), ["Paint the fence", "Mend the bike"].map(Arc::<str>::from).to_vec()]
    });
    let order = chores.setter();
    let list = |place: usize| {
        let items = chores.get()[place].clone();
        let on_move = Callback::with((order, place), |(order, place), moved: Moved| {
            let place = *place;
            order.update(move |lists| {
                let from = LISTS.iter().position(|list| *list == &*moved.from_list).unwrap_or(place);
                if moved.from < lists[from].len() {
                    let chore = lists[from].remove(moved.from);
                    lists[place].insert(moved.to, chore);
                }
            })
        });
        let row = Function::with((theme, items.clone()), chore);
        reorder(ReorderProps { group: "chores".into(), ..ReorderProps::new(LISTS[place], items, row, on_move) })
    };
    let titled = |place: usize, title: &str| {
        column()
            .expand(1)
            .gap(8)
            .child(text(title.to_owned()).font_size(theme.text_size).color(theme.muted))
            .child(list(place).expand(1))
    };
    row().gap(16).max_width(620).child(titled(0, "Today")).child(titled(1, "Later"))
}
