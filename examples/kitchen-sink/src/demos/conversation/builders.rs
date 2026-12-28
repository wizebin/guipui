use guipui::component::Cx;
use guipui::element::{Element, column, row, text, uneven_list};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::badge::avatar;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const SAID: [(&str, &str); 4] = [
    ("Fern Hollow", "Is anyone going up to the pond today?"),
    ("Moss Banks", "I am, after lunch."),
    (
        "Fern Hollow",
        "Could you take the long net, and see whether the reeds need cutting back? They were nearly over the path last week, and the little ones like to run along there.",
    ),
    ("Moss Banks", "Will do. I'll bring back a jar of water for the tests as well."),
];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let count = cx.state("count", || 2000usize);
    let line = move |place: usize| {
        let (who, words) = SAID[place % SAID.len()];
        let said = column()
            .expand(1)
            .gap(2)
            .child(text(format!("{who}, {}", place + 1)).font_size(12).color(theme.muted))
            .child(text(words).font_size(14).color(theme.text));
        row().key(format!("said-{place}")).pad_xy(12, 7).gap(10).child(avatar(who, 28.0)).child(said)
    };
    let lines = uneven_list(*count.get(), 50, line).key("conversation").sticks_to_end().expand(1);
    let more = button(&theme, "Say more", Tone::Primary).key("more").on_press(count.update(|count| *count += 1));
    column()
        .gap(10)
        .child(column().height(300).pad(1).paint(theme.boxed(theme.surface, theme.line)).child(lines))
        .child(row().align(Align::Center).child(more))
}
