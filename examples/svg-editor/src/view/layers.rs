use std::sync::Arc;

use guipui::access::Role;
use guipui::element::{Element, column, list, row, stack, text};
use guipui::event::{Direction, PointerPhase};
use guipui::geometry::Insets;
use guipui::paint::{Border, Paint, Sides, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_widgets::controls::divider;
use guipui_widgets::theme::Theme;

use super::icons::{Icon, icon};
use super::parts::small;
use crate::app::layers::{Landing, ROW, Row};
use crate::app::{App, Msg};

const INDENT: f32 = 16.0;

fn twisty(theme: &Theme, line: &Row) -> Element<Msg> {
    let holder = row().size(18, 18).justify(Justify::Center).align(Align::Center);
    let Some(open) = line.open else { return holder };
    let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
    holder
        .key(format!("open-{}", line.key.0))
        .radius(4)
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(Msg::LayerOpen(line.key, !open))
        .role(Role::Button)
        .label(format!("{} {}", if open { "Close" } else { "Open" }, line.name))
        .expanded(open)
        .child(icon(Icon::Chevron, 10.0, theme.muted).transform(Transform { rotate: turn, ..Transform::default() }))
}

fn layer(theme: &Theme, line: &Row, place: usize, landing: Option<Landing>) -> Element<Msg> {
    let theme = *theme;
    let key = line.key;
    let ink = if line.hidden { theme.muted.mix(theme.surface, 0.4) } else { theme.text };
    let into = landing == Some(Landing::Into(place));
    let face = match line.selected || into {
        true => theme.accent.with_alpha(0.3),
        false => theme.accent.with_alpha(0.0),
    };
    let over = if line.selected { face } else { theme.text.with_alpha(0.06) };
    let clear = Border { width: 2.0, colors: Sides::all(theme.focus.with_alpha(0.0)) };
    let name = row()
        .key(format!("layer-{}", key.0))
        .expand(1)
        .height(ROW)
        .gap(6)
        .align(Align::Center)
        .padding(Insets { left: 4.0, right: 4.0, ..Insets::ZERO })
        .paint(Paint { border: Some(clear), radius: 4.0, ..Paint::default() })
        .focused(|paint| theme.focused(paint))
        .on_pointer(move |event| match event.phase {
            PointerPhase::Down => Msg::LayerDown { key, modifiers: event.modifiers },
            PointerPhase::Move => Msg::LayerDrag { key, down: event.local.y },
            PointerPhase::Up => Msg::LayerUp,
        })
        .on_nav({
            let open = line.open;
            move |direction| match (direction, open) {
                (Direction::Right, Some(false)) => Some(Msg::LayerOpen(key, true)),
                (Direction::Left, Some(true)) => Some(Msg::LayerOpen(key, false)),
                _ => None,
            }
        })
        .on_press(Msg::LayerPress(key))
        .role(Role::Button)
        .selected(line.selected)
        .label(line.name.to_string())
        .child(icon(Icon::Kind(line.kind), 14.0, theme.muted))
        .child(text(line.name.to_string()).font_size(theme.text_size - 0.5).color(ink).truncate().expand(1));
    let eye = row()
        .key(format!("eye-{}", key.0))
        .size(24, 24)
        .justify(Justify::Center)
        .align(Align::Center)
        .radius(4)
        .hovered(|paint| Paint { background: Some(theme.text.with_alpha(0.1)), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(Msg::LayerHide(key, !line.hidden))
        .role(Role::Button)
        .label(format!("{} {}", if line.hidden { "Show" } else { "Hide" }, line.name))
        .child(icon(
            if line.hidden { Icon::EyeShut } else { Icon::Eye },
            14.0,
            if line.hidden { ink } else { theme.muted },
        ));
    let above = (landing == Some(Landing::Above(place))).then(|| {
        column()
            .absolute()
            .align_y(Align::Start)
            .width(Length::Parent(1.0))
            .height(2)
            .background(theme.accent)
            .decorative()
    });
    stack()
        .height(ROW)
        .width(Length::Fill(1.0))
        .child(
            row()
                .size(Length::Fill(1.0), ROW)
                .align(Align::Center)
                .padding(Insets { left: 6.0 + line.depth as f32 * INDENT, right: 6.0, ..Insets::ZERO })
                .background(face)
                .hovered(|paint| Paint { background: Some(over), ..paint })
                .child(twisty(&theme, line))
                .child(name)
                .child(eye),
        )
        .child(above)
}

pub fn layers(theme: &Theme, app: &App) -> Element<Msg> {
    let theme = *theme;
    let rows = Arc::new(app.rows());
    let landing = app.layer_drag.map(|drag| drag.landing);
    let count = rows.len();
    let title = column().pad_xy(12, 8).child(small(&theme, "Layers", theme.muted).weight(600).role(Role::Heading));
    let body = match count {
        0 => column().pad_xy(12, 4).child(small(&theme, "Draw something, or drop an SVG file here.", theme.muted)),
        _ => list(count, ROW, move |place| layer(&theme, &rows[place], place, landing))
            .key("layers")
            .role(Role::List)
            .label("Layers")
            .size(Length::Fill(1.0), Length::Fill(1.0)),
    };
    column().width(Length::Fill(1.0)).expand(3).min_height(120).child(divider(&theme)).child(title).child(body)
}
