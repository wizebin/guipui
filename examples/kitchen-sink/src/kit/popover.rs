use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, column};
use guipui::style::Float;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::menu::popup;
use guipui_widgets::theme::theme;

use crate::kit::look::shadow;

#[component]
pub fn popover<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    label: String,
    #[prop(default = Float::below().gap(6))] place: Float,
    #[prop(default = 260.0)] width: f32,
    children: Vec<Element<M>>,
) -> Element<M> {
    let theme = theme(cx);
    let open = cx.state("open", || false);
    let (color, offset, blur) = shadow(&theme);
    let content = column()
        .key(format!("{name}-popover"))
        .width(width)
        .pad(14)
        .gap(10)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(color, offset, blur)
        .role(Role::Dialog)
        .label(label.clone())
        .children(children);
    button(&theme, label, Tone::Plain)
        .key(name)
        .on_press(open.toggle())
        .expanded(*open.get())
        .child(open.get().then(|| popup(content, place, open.set(false))))
}
