use guipui::component::Cx;
use guipui::element::{Element, tile_list};
use guipui::platform::Cursor;
use guipui_macros::{component, rsx};
use guipui_widgets::hsv::{Hsv, hex};
use guipui_widgets::theme::{ink_on, theme};

use crate::app::Msg;

const TILES: usize = 100_000;

fn shade(place: usize) -> Hsv {
    let along = place as f32 / TILES as f32;
    Hsv { hue: along, saturation: 0.35 + 0.5 * (along * 900.0).sin().abs(), value: 0.85 }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let picked = cx.state("picked", || 0usize);
    let (chosen, pick) = (*picked.get(), picked.setter());
    let tile = move |place: usize| {
        let color = shade(place).color();
        let tile = rsx! {
            <row
                key={format!("tile-{place}")}
                pad=6
                radius=6
                background={color}
                cursor={Cursor::Pointer}
                on_press={pick.set(place)}
            >
                <text font_size=11 color={ink_on(color)}>{hex(color)}</text>
            </row>
        };
        if place == chosen { tile.outline(2, theme.focus) } else { tile }
    };
    rsx! {
        <column gap=10>
            <column height=300 pad=1 paint={theme.boxed(theme.surface, theme.line)}>
                {tile_list(TILES, 84, 56, tile).key("shades").gap(8).pad(8).expand(1)}
            </column>
            <text key="said" font_size=14 color={theme.muted}>{hex(shade(chosen).color())}" of "{TILES}</text>
        </column>
    }
}
