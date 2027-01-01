use guipui::component::Cx;
use guipui::element::Element;
use guipui_2d::scene::drawn;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::slider;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::lake::draw_lake;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let wind = cx.state("wind", || 0.4f32);
    let blows = wind.setter();
    rsx! {
        <column gap=14>
            {drawn(*wind.get(), draw_lake).height(360).radius(theme.radius).label("A lake with reeds and a boat")}
            <text color={theme.muted}>"Wind"</text>
            {slider(&theme, *wind.get(), move |part| blows.set(part)).key("wind").label("Wind")}
        </column>
    }
}
