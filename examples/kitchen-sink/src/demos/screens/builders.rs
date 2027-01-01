use guipui::component::Cx;
use guipui::element::{Element, column, row};
use guipui_2d::scene::drawn;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::wall::{Wall, draw_wall};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let wall = cx.state("wall", Wall::new);
    let pictures = drawn(wall.get().hung.clone(), draw_wall).label("A pond, some blocks and a painting on a wall");
    column().gap(14).child(pictures.height(300).radius(theme.radius)).child(
        row()
            .gap(10)
            .child(button(&theme, "Splash", Tone::Primary).key("splash").on_press(wall.update(Wall::splash)))
            .child(button(&theme, "Clean paper", Tone::Plain).key("clear").on_press(wall.update(Wall::clear))),
    )
}
