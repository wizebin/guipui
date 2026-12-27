use guipui::component::Cx;
use guipui::element::{Element, column, list, row, text};
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const ROWS: usize = 1_000_000;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let picked = cx.state("picked", || 0usize);
    let (chosen, pick) = (*picked.get(), picked.setter());
    let line = move |place: usize| {
        let face = if place == chosen { theme.accent.with_alpha(0.25) } else { theme.surface };
        row()
            .key(format!("line-{place}"))
            .pad_xy(12, 0)
            .gap(12)
            .align(Align::Center)
            .background(face)
            .hovered(|paint| Paint { background: Some(theme.accent.with_alpha(0.12)), ..paint })
            .focused(|paint| theme.focused(paint))
            .cursor(Cursor::Pointer)
            .on_press(pick.set(place))
            .child(text(format!("Row {place}")).font_size(14).color(theme.text).expand(1))
            .child(text(format!("{} points", place * place % 97)).font_size(12).color(theme.muted))
    };
    let lines = list(ROWS, 32, line).key("lines").expand(1);
    let said = text(format!("Row {chosen} of a million, few of them built"));
    column()
        .gap(10)
        .child(column().height(260).paint(theme.boxed(theme.surface, theme.line)).pad(1).child(lines))
        .child(said.key("said").font_size(14).color(theme.muted))
}
