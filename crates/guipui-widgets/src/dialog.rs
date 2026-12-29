//! A box over the page that has to be answered.

use guipui::access::Role;
use guipui::component::IntoAction;
use guipui::element::{Element, IntoChildren, column, scroll, text};
use guipui::paint::{Color, Paint};
use guipui::style::{Align, Float, Justify, Length};
use guipui::text::words::IntoText;

use crate::menu::shadow;
use crate::safe_area::safe_area;
use crate::theme::Theme;

/// Between a dialog and the edges of a window that's hardly bigger.
const EDGE: f32 = 12.0;

/// Over everything else, which can't be used until it closes. Escape does `close`, as does pressing outside it.
pub fn dialog<M: Clone + Send + Sync + 'static, Words, Marker>(
    theme: &Theme,
    title: impl IntoText<Words>,
    body: impl IntoChildren<M>,
    close: impl IntoAction<M, Marker>,
) -> Element<M> {
    let (color, offset, blur) = shadow(theme);
    let title = title.into_text();
    let window = column()
        .key("dialog")
        .role(Role::Dialog)
        .label(&*title)
        .width(Length::Fill(1.0))
        .max_width(theme.dialog_width)
        .pad(20)
        .gap(14)
        .paint(Paint { radius: theme.radius * 2.0, ..theme.boxed(theme.surface, theme.line) })
        .soft_shadow(color, offset, blur * 1.5)
        .focus_scope()
        .on_dismiss(close)
        .child(text(title).font_size(theme.text_size + 4.0).color(theme.text).role(Role::Heading).level(1))
        .child(body);
    // One that's taller than what it's in scrolls.
    let clear = safe_area(column().pad(EDGE).align(Align::Center).child(window));
    let room = column().min_height(Length::Parent(1.0)).justify(Justify::Center).child(clear);
    scroll().float(Float::screen()).background(Color::BLACK.with_alpha(0.5)).blocks_pointer(true).child(room)
}
