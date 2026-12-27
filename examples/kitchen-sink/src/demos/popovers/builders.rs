use guipui::component::Cx;
use guipui::element::{Element, row, text};
use guipui::style::Float;
use guipui_macros::component;
use guipui_widgets::controls::{checkbox, slider};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::popover::{PopoverProps, popover};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let width = cx.state("width", || 0.5f32);
    let done = cx.state("done", || true);
    let shown = text(format!("{:.0} wide", 100.0 + width.get() * 900.0)).font_size(14).color(theme.text);
    let size = popover(PopoverProps {
        name: "size",
        label: "Size".to_owned(),
        children: vec![shown, slider(&theme, *width.get(), width.setter()).key("width").label("Width")],
        ..PopoverProps::default()
    });
    let filter = popover(PopoverProps {
        name: "filter",
        label: "Filter".to_owned(),
        place: Float::above().gap(6),
        width: 200.0,
        children: vec![checkbox(&theme, *done.get(), "Show what's done").key("done").on_press(done.toggle())],
    });
    row().gap(12).child(size).child(filter)
}
