use guipui::component::Cx;
use guipui::element::Element;
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const ROWS: usize = 1_000_000;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let picked = cx.state("picked", || 0usize);
    let (chosen, pick) = (*picked.get(), picked.setter());
    let line = move |place: usize| {
        let face = if place == chosen { theme.accent.with_alpha(0.25) } else { theme.surface };
        rsx! {
            <row
                key={format!("line-{place}")}
                pad_xy=(12, 0)
                gap=12
                align={Align::Center}
                background={face}
                hovered={|paint| Paint { background: Some(theme.accent.with_alpha(0.12)), ..paint }}
                focused={|paint| theme.focused(paint)}
                cursor={Cursor::Pointer}
                on_press={pick.set(place)}
            >
                <text font_size=14 color={theme.text} expand=1>"Row "{place}</text>
                <text font_size=12 color={theme.muted}>{place * place % 97}" points"</text>
            </row>
        }
    };
    rsx! {
        <column gap=10>
            <column height=260 paint={theme.boxed(theme.surface, theme.line)} pad=1>
                <list count={ROWS} extent=32 row={line} key="lines" expand=1 />
            </column>
            <text key="said" font_size=14 color={theme.muted}>"Row "{chosen}" of a million, few of them built"</text>
        </column>
    }
}
