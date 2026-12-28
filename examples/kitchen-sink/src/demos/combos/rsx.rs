use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::combo::{ComboProps, combo};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const FRUIT: [&str; 10] =
    ["Apple", "Apricot", "Banana", "Blackberry", "Cherry", "Fig", "Grape", "Mango", "Peach", "Plum"];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let fruit = cx.state("fruit", String::new);
    let known = FRUIT.iter().any(|known| known.eq_ignore_ascii_case(fruit.get()));
    let said = match fruit.get().as_str() {
        "" => "Type a letter, or open the list".to_owned(),
        fruit if known => format!("{fruit} is on the list"),
        fruit => format!("{fruit} is your own"),
    };
    rsx! {
        <column gap=10 max_width=300>
            {combo(ComboProps {
                name: "fruit".into(),
                value: fruit.get().as_str().into(),
                options: FRUIT.map(Arc::from).to_vec(),
                placeholder: "Any fruit".into(),
                on_change: fruit.setter().into(),
            })}
            <text key="said" font_size={theme.text_size} color={theme.muted}>{said}</text>
        </column>
    }
}
