use guipui::component::Cx;
use guipui::element::{Element, column, text};
use guipui::geometry::Insets;
use guipui_macros::component;
use guipui_widgets::controls::checkbox;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const TOPPINGS: [&str; 3] = ["Mushrooms", "Olives", "Basil"];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let picked = cx.state("picked", || [true, false, false]);
    let count = picked.get().iter().filter(|picked| **picked).count();
    let every = count == TOPPINGS.len();
    let toppings = TOPPINGS.iter().enumerate().map(|(place, topping)| {
        checkbox(&theme, picked.get()[place], *topping)
            .key(format!("topping-{place}"))
            .on_press(picked.update(move |picked| picked[place] = !picked[place]))
    });
    let said = text(format!("{count} of 3 on the pizza")).key("count");
    column()
        .gap(6)
        .child(checkbox(&theme, every, "Everything").key("everything").on_press(picked.set([!every; 3])))
        .child(column().gap(6).padding(Insets { left: 26.0, ..Insets::ZERO }).children(toppings))
        .child(said.font_size(theme.text_size).color(theme.muted))
}
