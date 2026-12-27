use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Float;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{checkbox, slider};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::popover::{PopoverProps, popover};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let width = cx.state("width", || 0.5f32);
    let done = cx.state("done", || true);
    rsx! {
        <row gap=12>
            <popover name="size" label="Size">
                <text font_size=14 color={theme.text}>{format!("{:.0} wide", 100.0 + width.get() * 900.0)}</text>
                {slider(&theme, *width.get(), width.setter()).key("width").label("Width")}
            </popover>
            <popover name="filter" label="Filter" place={Float::above().gap(6)} width=200.0>
                {checkbox(&theme, *done.get(), "Show what's done").key("done").on_press(done.toggle())}
            </popover>
        </row>
    }
}
