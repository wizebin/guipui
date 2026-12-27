use guipui::component::Cx;
use guipui::element::Element;
use guipui::geometry::Insets;
use guipui_macros::{component, rsx};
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
    rsx! {
        <column gap=6>
            {checkbox(&theme, every, "Everything").key("everything").on_press(picked.set([!every; 3]))}
            <column gap=6 padding={Insets { left: 26.0, ..Insets::ZERO }}>{toppings.collect::<Vec<_>>()}</column>
            <text key="count" font_size={theme.text_size} color={theme.muted}>{count}" of 3 on the pizza"</text>
        </column>
    }
}
