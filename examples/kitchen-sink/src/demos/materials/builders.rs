use guipui::component::Cx;
use guipui::element::{Element, column, text};
use guipui_2d::scene::drawn;
use guipui_macros::component;
use guipui_widgets::controls::slider;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::lake::draw_lake;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let wind = cx.state("wind", || 0.4f32);
    let blows = wind.setter();
    column()
        .gap(14)
        .child(drawn(*wind.get(), draw_lake).height(360).radius(theme.radius).label("A lake with reeds and a boat"))
        .child(text("Wind").color(theme.muted))
        .child(slider(&theme, *wind.get(), move |part| blows.set(part)).key("wind").label("Wind"))
}
