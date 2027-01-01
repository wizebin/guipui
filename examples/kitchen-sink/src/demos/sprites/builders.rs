use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, column, text};
use guipui_2d::scene::drawn;
use guipui_macros::component;
use guipui_widgets::controls::slider;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::pond::{Pond, draw_pond};

const MOST: f32 = 400.0;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let part = cx.state("part", || 0.06f32);
    let fish = (*part.get() * MOST).round() as usize;
    let many = part.setter();
    let pond = drawn(Pond { fish }, draw_pond)
        .height(300)
        .radius(12)
        .role(Role::Image)
        .label(format!("A pond with {fish} fish"));
    column()
        .gap(14)
        .child(pond)
        .child(text(format!("{fish} fish")).color(theme.muted))
        .child(slider(&theme, *part.get(), move |part| many.set(part)).key("fish").label("Fish"))
}
