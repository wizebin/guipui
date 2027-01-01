use guipui::component::Cx;
use guipui::element::Element;
use guipui::paint::Color;
use guipui::style::Align;
use guipui_2d::scene::drawn;
use guipui_macros::{component, rsx};
use guipui_widgets::choice::segmented;
use guipui_widgets::controls::switch;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::room::{CAMERA, CAT, CHANNELS, draw_cat, draw_walls, light, tv};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let (channel, lamp) = (cx.state("channel", || 0usize), cx.state("lamp", || true));
    let camera = CAMERA();
    let name = rsx! { <text font_size=13 color={Color::WHITE}>"Miso"</text> };
    rsx! {
        <column gap=14>
            <stack key="room" height=360 radius={theme.radius} clip>
                {drawn((), draw_walls).label("A room at night")}
                {tv(*channel.get())}
                {drawn((), draw_cat).label("A cat in front of the TV")}
                {light(*lamp.get(), *channel.get())}
                {camera.pin((CAT.x, CAT.y - 80.0), name)}
            </stack>
            <row gap=16 align={Align::Center}>
                {segmented(&theme, "channel", &CHANNELS, *channel.get(), channel.setter())}
                {switch(&theme, *lamp.get(), "Lamp").key("lamp").on_press(lamp.toggle())}
            </row>
        </column>
    }
}
