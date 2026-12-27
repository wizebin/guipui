use guipui::access::Role;
use guipui::element::{Element, column, row, spacer, text};
use guipui::geometry::Axis;
use guipui::group::Group;
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button};

use crate::app::{App, Msg, Tool};
use crate::keys::command;
use crate::platform::BROWSER;
use crate::view::THEME;
use crate::view::controls::{Tool as Control, caption, gauge, separator};
use crate::view::icons::Icon;

const SIDE: f32 = 32.0;

/// A browser keeps these for its own windows.
fn new_keys() -> String {
    if BROWSER { String::new() } else { command("N") }
}

fn strip() -> Element<Msg> {
    row().width(Length::Fill(1.0)).pad_xy(8, 0).gap(4).align(Align::Center).background(THEME.surface)
}

pub fn bar(app: &App) -> Element<Msg> {
    let title = row()
        .align(Align::Center)
        .gap(8)
        .child(text(app.title()).key("title").font_size(13).weight(600).color(THEME.text).truncate())
        .child(app.notice.as_ref().map(|notice| caption(notice.as_str()).key("notice").truncate()));
    strip()
        .height(44)
        .role(Role::Group)
        .label("File")
        .group(Group::list(Axis::Horizontal))
        .child(Control::new(Icon::New, "New animation").keys(&new_keys()).button(SIDE, Msg::New))
        .child(Control::new(Icon::Open, "Open").keys(&command("O")).button(SIDE, Msg::Open))
        .child(Control::new(Icon::Save, "Save").keys(&command("S")).button(SIDE, Msg::Save))
        .child(separator())
        .child(Control::new(Icon::Undo, "Undo").keys(&command("Z")).enabled(app.can_undo()).button(SIDE, Msg::Undo))
        .child(
            Control::new(Icon::Redo, "Redo").keys(&command("Shift+Z")).enabled(app.can_redo()).button(SIDE, Msg::Redo),
        )
        .child(separator())
        .child(Control::new(Icon::Canvas, "Canvas size and paper").button(SIDE, Msg::CanvasSize))
        .child(title.expand(1).pad_xy(8, 0))
        .child(zoom(app))
        .child(separator())
        .child(button(&THEME, "Export", Tone::Primary).key("export").hint(command("E")).on_press(Msg::Export))
}

fn zoom(app: &App) -> Element<Msg> {
    let shown = format!("{:.0}%", app.camera.zoom * 100.0);
    row()
        .align(Align::Center)
        .role(Role::Group)
        .label("Zoom")
        .child(Control::new(Icon::Minus, "Zoom out").keys("-").button(26.0, Msg::Zoom { closer: false }))
        .child(
            button(&THEME, shown, Tone::Quiet)
                .key("zoom-fit")
                .width(62)
                .pad(0)
                .hint("Fit the canvas in view  0")
                .on_press(Msg::ZoomFit),
        )
        .child(Control::new(Icon::Plus, "Zoom in").keys("=").button(26.0, Msg::Zoom { closer: true }))
}

fn tool_button(app: &App, tool: Tool) -> Element<Msg> {
    let (icon, label, keys) = match tool {
        Tool::Pen => (Icon::Pen, "Pen", "B"),
        Tool::Eraser => (Icon::Eraser, "Eraser", "E"),
        Tool::Fill => (Icon::Fill, "Fill", "G"),
        Tool::Picker => (Icon::Picker, "Pick a colour", "I"),
        Tool::Hand => (Icon::Hand, "Move the view", "H, or hold Space"),
    };
    let on = app.tool == tool;
    Control::new(icon, label).keys(keys).on(on).button(36.0, Msg::Tool(tool)).selected(on)
}

pub fn tools(app: &App) -> Element<Msg> {
    column()
        .width(52)
        .pad(8)
        .gap(4)
        .background(THEME.surface)
        .role(Role::Group)
        .label("Tools")
        .group(Group::list(Axis::Vertical))
        .children(Tool::ALL.into_iter().map(|tool| tool_button(app, tool)))
}

pub fn options(app: &App) -> Element<Msg> {
    let size = app.size();
    let shown = if size.fract() == 0.0 { format!("{size:.0} px") } else { format!("{size:.1} px") };
    let about = match app.tool {
        Tool::Pen | Tool::Eraser => None,
        Tool::Fill => Some("Fills up to the lines on every layer that shows"),
        Tool::Picker => Some("Takes the colour under the pointer. Alt does the same with any tool"),
        Tool::Hand => Some("Drag to move the view. Hold Alt or a command key and scroll to zoom"),
    };
    let opacity = gauge("Opacity", app.opacity, 110.0, format!("{:.0}%", app.opacity * 100.0), Msg::Opacity);
    let lines = matches!(app.tool, Tool::Pen | Tool::Eraser);
    strip()
        .height(38)
        .gap(18)
        .pad_xy(14, 0)
        .background(THEME.raised.mix(THEME.surface, 0.5))
        .role(Role::Group)
        .label("Tool options")
        .child(lines.then(|| gauge("Size", app.size_share(), 150.0, shown, Msg::Size)))
        .child((lines || app.tool == Tool::Fill).then_some(opacity))
        .child(lines.then(|| {
            gauge("Smoothing", app.smoothing, 110.0, format!("{:.0}%", app.smoothing * 100.0), Msg::Smoothing)
        }))
        .child(about.map(caption))
        .child(spacer())
}
