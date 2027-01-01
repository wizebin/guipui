use guipui::component::Cx;
use guipui::element::{Element, column, row, stack, text};
use guipui::paint::Color;
use guipui::style::Align;
use guipui_2d::scene::drawn;
use guipui_macros::component;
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
    let name = text("Miso").font_size(13).color(Color::WHITE);
    let room = stack()
        .key("room")
        .height(360)
        .radius(theme.radius)
        .clip()
        .child(drawn((), draw_walls).label("A room at night"))
        .child(tv(*channel.get()))
        .child(drawn((), draw_cat).label("A cat in front of the TV"))
        .child(light(*lamp.get(), *channel.get()))
        .child(camera.pin((CAT.x, CAT.y - 80.0), name));
    column().gap(14).child(room).child(
        row()
            .gap(16)
            .align(Align::Center)
            .child(segmented(&theme, "channel", &CHANNELS, *channel.get(), channel.setter()))
            .child(switch(&theme, *lamp.get(), "Lamp").key("lamp").on_press(lamp.toggle())),
    )
}
