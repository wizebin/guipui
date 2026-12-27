use guipui::component::{Cx, copy};
use guipui::element::{Element, column, hscroll, row, spacer, text};
use guipui::geometry::Insets;
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::code::{MONOSPACE, line_numbers, match_plugin};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::language::Language;
use guipui_widgets::theme::theme;

use crate::kit::look::card;

const SIZE: f32 = 12.5;
const COPIED_SECONDS: f32 = 1.5;

#[component]
pub fn code_view<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    title: String,
    source: &'static str,
    plain: bool,
) -> Element<M> {
    let theme = theme(cx);
    let source = source.trim_end();
    let copied = cx.state("copied", || 0u32);
    let again = copied.setter();
    let showing = *copied.get();
    cx.effect("forget", showing, move |effects| {
        if showing > 0 {
            effects.after(COPIED_SECONDS, again.set(0));
        }
    });
    let tinted = cx.memo("tinted", (source, theme, plain), || {
        if plain { Vec::new() } else { Language::rust().tinted(source, &theme) }
    });
    let lines = source.lines().count();
    let label = if showing > 0 { "Copied" } else { "Copy" };
    let press = (again.update(|copied| *copied += 1), copy::<M>(source));
    column()
        .key(name)
        .paint(card(&theme))
        .child(
            row()
                .padding(Insets { top: 6.0, right: 6.0, bottom: 0.0, left: 16.0 })
                .align(Align::Center)
                .child(text(title).font(MONOSPACE).font_size(SIZE - 0.5).color(theme.muted))
                .child(spacer())
                .child(button(&theme, label, Tone::Quiet).key(format!("{name}-copy")).height(28).on_press(press)),
        )
        .child(
            hscroll()
                .key(format!("{name}-lines"))
                .pad_xy(16, 12)
                .gap(16)
                .child(line_numbers(&theme, lines, SIZE))
                .child(
                    text(source)
                        .font(MONOSPACE)
                        .font_size(SIZE)
                        .color(theme.text)
                        .key(format!("{name}-text"))
                        .shrink(0)
                        .spans(tinted)
                        .selectable()
                        .plugin(match_plugin(&theme)),
                ),
        )
}
