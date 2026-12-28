use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, row, text, tiles, wrap};
use guipui::style::Align;
use guipui_macros::component;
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
    let swatch = |swatch: Swatch| {
        let edge = if swatch == mine { theme.focus } else { theme.line };
        let sample = column().size(22, 22).radius(5).background(swatch.of(&theme)).border(1, theme.line);
        let words = column()
            .child(text(swatch.name()).font_size(13).color(theme.text))
            .child(text(hex(swatch.of(&theme))).font_size(11).color(theme.muted));
        row()
            .key(format!("swatch-{}", swatch.name()))
            .pad(8)
            .gap(10)
            .align(Align::Center)
            .paint(theme.boxed(theme.background, edge))
            .focused(|paint| theme.focused(paint))
            .on_press(editing.set(swatch))
            .selected(swatch == mine)
            .child(sample)
            .child(words)
    };
    let presets = segmented(&theme, "preset", &Preset::NAMES, Preset::of(&theme) as usize, Callback::new(Msg::preset));
    let picker = color_picker(ColorPickerProps {
        name: "swatch".into(),
        value: mine.of(&theme),
        on_change: Callback::new(move |color| Msg::Paint(mine, color)),
    });
    let round = Callback::new(|along| Msg::Round(along * ROUNDEST));
    let grow = Callback::new(|along| Msg::TextSize(11.0 + along * 7.0));
    let words = |name: &str, value: f32| text(format!("{name}, {value:.0}")).font_size(13).color(theme.text);
    let shape = column()
        .width(300)
        .gap(6)
        .child(words("Corners", theme.radius))
        .child(slider(&theme, theme.radius / ROUNDEST, round).key("corners").label("Corners"))
        .child(words("Text", theme.text_size))
        .child(slider(&theme, (theme.text_size - 11.0) / 7.0, grow).key("text-size").label("Text size"));
    column()
        .gap(16)
        .child(row().child(presets))
        .child(wrap().gap(20).child(picker).child(shape))
        .child(tiles(140).gap(8).children(Swatch::ALL.map(swatch)))
}
