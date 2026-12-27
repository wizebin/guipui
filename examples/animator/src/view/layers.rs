use std::sync::Arc;

use guipui::access::Role;
use guipui::element::{Element, column, row, scroll, spacer, text};
use guipui::event::{Direction, PointerEvent, PointerPhase};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Length};
use guipui_widgets::controls::{divider, field};

use crate::app::{App, Msg};
use crate::document::Layer;
use crate::view::controls::{Tool, gauge, heading};
use crate::view::icons::Icon;
use crate::view::{LAYER_NAME, THEME};

const ROW: f32 = 34.0;
const GAP: f32 = 2.0;

pub fn dragged_by(at: f32, length: f32, step: f32) -> i32 {
    let past = if at < 0.0 { at } else { (at - length).max(0.0) };
    (past / step).round() as i32
}

fn name(layer: &Layer, typed: Option<&str>) -> Element<Msg> {
    let id = layer.id;
    match typed {
        Some(typed) => field(&THEME, typed)
            .key(LAYER_NAME)
            .label("Layer name")
            .expand(1)
            .height(26)
            .on_change(|text: &str| Msg::RenameTyped(text.to_owned()))
            .on_submit(Msg::RenameDone)
            .on_back(Msg::RenameCancel),
        None => text(layer.name.as_str())
            .font_size(13)
            .color(if layer.visible { THEME.text } else { THEME.muted })
            .truncate()
            .expand(1)
            .key(format!("layer-title-{id}")),
    }
}

fn line(app: &App, index: usize, layer: &Arc<Layer>) -> Element<Msg> {
    let id = layer.id;
    let chosen = index == app.layer;
    let typed = app.renaming.as_ref().filter(|(renamed, _)| *renamed == id).map(|(_, typed)| typed.as_str());
    let (seen, seen_label) = match layer.visible {
        true => (Icon::Seen, format!("Hide {}", layer.name)),
        false => (Icon::Hidden, format!("Show {}", layer.name)),
    };
    let (lock, lock_label) = match layer.locked {
        true => (Icon::Locked, format!("Unlock {}", layer.name)),
        false => (Icon::Unlocked, format!("Lock {}", layer.name)),
    };
    let face = if chosen { THEME.accent.with_alpha(0.32) } else { THEME.raised.with_alpha(0.0) };
    let clear = Border { width: 2.0, colors: Sides::all(THEME.focus.with_alpha(0.0)) };
    let follow = move |event: &PointerEvent| match event.phase {
        PointerPhase::Down => Some(Msg::PickLayer(id)),
        PointerPhase::Up => Some(Msg::Dropped),
        PointerPhase::Move => {
            // The list runs from the front of the picture to the back.
            let by = -dragged_by(event.local.y, event.size.height, ROW + GAP);
            (by != 0).then_some(Msg::DragLayer { id, by })
        }
    };
    let handle = row()
        .key(format!("layer-{id}"))
        .expand(1)
        .height(ROW)
        .pad_xy(6, 0)
        .align(Align::Center)
        .paint(Paint { border: Some(clear), radius: THEME.radius, ..Paint::default() })
        .focused(|paint| THEME.focused(paint))
        .role(Role::ListItem)
        .label(layer.name.as_str())
        .selected(chosen)
        .child(name(layer, typed));
    let handle = match typed {
        Some(_) => handle,
        None => handle.cursor(Cursor::Pointer).on_pointer(follow).on_press(Msg::PickLayer(id)),
    };
    row()
        .key(format!("layer-row-{id}"))
        .width(Length::Fill(1.0))
        .height(ROW)
        .pad_xy(4, 0)
        .gap(2)
        .align(Align::Center)
        .radius(THEME.radius)
        .background(face)
        .child(Tool::new(seen, &seen_label).button(24.0, Msg::ToggleVisible(id)))
        .child(handle)
        .child(chosen.then(|| Tool::new(Icon::Rename, "Rename").button(24.0, Msg::Rename(id))))
        .child(Tool::new(lock, &lock_label).button(24.0, Msg::ToggleLocked(id)))
}

pub fn panel(app: &App) -> Element<Msg> {
    let layers = &app.document.layers;
    let layer = &layers[app.layer];
    let share = f32::from(layer.opacity) / 255.0;
    let (first, last) = (app.layer == 0, app.layer + 1 == layers.len());
    let rows = layers.iter().enumerate().rev().map(|(index, layer)| line(app, index, layer));
    column()
        .width(Length::Fill(1.0))
        .expand(1)
        .role(Role::Group)
        .label("Layers")
        .child(divider(&THEME))
        .child(
            row()
                .pad_xy(12, 0)
                .height(40)
                .gap(2)
                .align(Align::Center)
                .child(heading("Layers"))
                .child(spacer())
                .child(Tool::new(Icon::Up, "Move layer up").enabled(!last).button(26.0, Msg::MoveLayer(1)))
                .child(Tool::new(Icon::Down, "Move layer down").enabled(!first).button(26.0, Msg::MoveLayer(-1)))
                .child(Tool::new(Icon::Bin, "Delete layer").enabled(layers.len() > 1).button(26.0, Msg::DeleteLayer))
                .child(Tool::new(Icon::Plus, "Add layer").button(26.0, Msg::AddLayer)),
        )
        .child(row().pad_xy(12, 0).height(32).align(Align::Center).child(gauge(
            "Opacity",
            share,
            116.0,
            format!("{:.0}%", share * 100.0),
            Msg::LayerOpacity,
        )))
        .child(
            scroll()
                .key("layers")
                .width(Length::Fill(1.0))
                .expand(1)
                .pad_xy(8, 6)
                .gap(GAP)
                .role(Role::List)
                .label("Layers, front first")
                .children(rows),
        )
}

pub fn along(direction: Direction) -> Option<i32> {
    match direction {
        Direction::Left => Some(-1),
        Direction::Right => Some(1),
        _ => None,
    }
}

pub const PAPER_EDGE: Color = Color::hex(0x55_5964);
