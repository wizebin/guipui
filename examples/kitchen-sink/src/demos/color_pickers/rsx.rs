use guipui::component::Cx;
use guipui::element::Element;
use guipui::paint::Color;
use guipui::style::{Align, Justify};
use guipui_macros::{component, rsx};

use crate::app::Msg;
use guipui_widgets::color_picker::{ColorPickerProps, color_picker};
use guipui_widgets::theme::ink_on;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let color = cx.state("color", || Color::hex(0x2a_9d8f));
    let shown = *color.get();
    rsx! {
        <wrap gap=24>
            {color_picker(ColorPickerProps { name: "paint".into(), value: shown, on_change: color.setter().into() })}
            <column size={(180, 120)} radius=12 background={shown} justify={Justify::Center} align={Align::Center}>
                <text font_size=20 weight=600 color={ink_on(shown)}>"Readable"</text>
            </column>
        </wrap>
    }
}
