use guipui::component::{Callback, Cx};
use guipui::element::{Element, tiles};
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::slider;
use guipui_widgets::theme::theme;

use crate::app::{Msg, Preset, Swatch};
use guipui_widgets::choice::segmented;
use guipui_widgets::color_picker::{ColorPickerProps, color_picker};
use guipui_widgets::hsv::hex;

const ROUNDEST: f32 = 16.0;

/// The theme belongs to the application, so changes go to it as messages. It hands the theme to everything with
/// `.provide(theme)`, and whatever reads it with `theme(cx)` is drawn again.
#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let editing = cx.state("editing", || Swatch::Accent);
    let mine = *editing.get();
    let swatches = Swatch::ALL.map(|swatch| {
        let edge = if swatch == mine { theme.focus } else { theme.line };
        rsx! {
            <row
                key={format!("swatch-{}", swatch.name())}
                pad=8
                gap=10
                align={Align::Center}
                paint={theme.boxed(theme.background, edge)}
                focused={|paint| theme.focused(paint)}
                on_press={editing.set(swatch)}
                selected={swatch == mine}
            >
                <column size={(22, 22)} radius=5 background={swatch.of(&theme)} border=(1, theme.line) />
                <column>
                    <text font_size=13 color={theme.text}>{swatch.name()}</text>
                    <text font_size=11 color={theme.muted}>{hex(swatch.of(&theme))}</text>
                </column>
            </row>
        }
    });
    rsx! {
        <column gap=16>
            <row>{segmented(&theme, "preset", &Preset::NAMES, Preset::of(&theme) as usize, Callback::new(Msg::preset))}</row>
            <wrap gap=20>
                {color_picker(ColorPickerProps {
                    name: "swatch".into(),
                    value: mine.of(&theme),
                    on_change: Callback::new(move |color| Msg::Paint(mine, color)),
                })}
                <column width=300 gap=6>
                    <text font_size=13 color={theme.text}>"Corners, "{format!("{:.0}", theme.radius)}</text>
                    {slider(&theme, theme.radius / ROUNDEST, Callback::new(|along| Msg::Round(along * ROUNDEST)))
                        .key("corners")
                        .label("Corners")}
                    <text font_size=13 color={theme.text}>"Text, "{format!("{:.0}", theme.text_size)}</text>
                    {slider(&theme, (theme.text_size - 11.0) / 7.0, Callback::new(|along| Msg::TextSize(11.0 + along * 7.0)))
                        .key("text-size")
                        .label("Text size")}
                </column>
            </wrap>
            {tiles(140).gap(8).children(swatches)}
        </column>
    }
}
