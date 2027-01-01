use guipui::component::Cx;
use guipui::element::Element;
use guipui_2d::scene::drawn;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::wall::{Wall, draw_wall};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let wall = cx.state("wall", Wall::new);
    let pictures = drawn(wall.get().hung.clone(), draw_wall).label("A pond, some blocks and a painting on a wall");
    rsx! {
        <column gap=14>
            {pictures.height(300).radius(theme.radius)}
            <row gap=10>
                {button(&theme, "Splash", Tone::Primary).key("splash").on_press(wall.update(Wall::splash))}
                {button(&theme, "Clean paper", Tone::Plain).key("clear").on_press(wall.update(Wall::clear))}
            </row>
        </column>
    }
}
