use guipui::access::Role;
use guipui::element::{Element, column, row, stack, text};
use guipui::event::{Key, PointerEvent, PointerPhase, Shortcut};
use guipui::geometry::{Insets, Rect, Size};
use guipui::paint::{Color, Paint};
use guipui::style::{Align, Justify, Length};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::Theme;

use crate::app::{App, Kind, Msg};
use crate::capture::WindowInfo;
use crate::display::Display;
use crate::selection::{Edge, Grip, Selection};
use crate::view::glyphs::Glyph;
use crate::view::parts::{at, icon_text_button, small, words};

const SHADE: Color = Color::srgba(0.02, 0.03, 0.08, 0.5);
/// Never quite clear: macOS lets the pointer through a window wherever it has nothing drawn.
const FAINT: Color = Color::srgba(0.0, 0.0, 0.0, 0.02);
const REACH: f32 = 14.0;
const KNOB: f32 = 9.0;
const TOOLBAR: Size = Size::new(236.0, 50.0);
const NEXT: f32 = 122.0;
const TAG: Size = Size::new(132.0, 26.0);
const GAP: f32 = 12.0;
const BIG_STEP: i32 = 10;

fn gripped(element: Element<Msg>, on: usize, grip: Grip) -> Element<Msg> {
    element.cursor(grip.cursor()).on_pointer(move |event: &PointerEvent| match event.phase {
        PointerPhase::Down => Msg::Grab(on, grip, event.position),
        PointerPhase::Move => Msg::Drag(event.position),
        PointerPhase::Up => Msg::Release(event.position),
    })
}

fn shades(area: &Rect, size: Size) -> [Element<Msg>; 4] {
    let below = size.height - area.bottom();
    let around = [
        Rect::new(0.0, 0.0, size.width, area.y),
        Rect::new(0.0, area.bottom(), size.width, below),
        Rect::new(0.0, area.y, area.x, area.height),
        Rect::new(area.right(), area.y, size.width - area.right(), area.height),
    ];
    around.map(|rect| at(column().background(SHADE), rect))
}

fn knob(theme: &Theme) -> Element<Msg> {
    column().size(KNOB, KNOB).radius(KNOB * 0.5).background(Color::WHITE).border(1.5, theme.accent)
}

fn edge_handle(theme: &Theme, area: &Rect, edge: Edge, on: usize, scale: f32) -> Element<Msg> {
    let half = REACH * 0.5;
    let rect = match edge {
        Edge::Left => Rect::new(area.x - half, area.y, REACH, area.height),
        Edge::Right => Rect::new(area.right() - half, area.y, REACH, area.height),
        Edge::Top => Rect::new(area.x, area.y - half, area.width, REACH),
        Edge::Bottom => Rect::new(area.x, area.bottom() - half, area.width, REACH),
    };
    let place = match edge {
        Edge::Left => area.x,
        Edge::Right => area.right(),
        Edge::Top => area.y,
        Edge::Bottom => area.bottom(),
    };
    let lit = Paint { background: Some(theme.accent.with_alpha(0.55)), radius: 4.0, ..Paint::default() };
    let handle = column()
        .key(format!("edge-{edge:?}"))
        .justify(Justify::Center)
        .align(Align::Center)
        .focused(|_| lit)
        .focusable(true)
        .on_focus(move |focused| Msg::EdgeFocus(edge, focused))
        .on_key(|key| (key == Key::Enter).then_some(Msg::Confirm))
        .role(Role::Slider)
        .label(format!("{}, {} pixels", edge.name(), (place * scale).round()))
        .child(knob(theme));
    at(gripped(handle, on, Grip::Side(edge)), rect)
}

fn corner_handle(theme: &Theme, area: &Rect, grip: Grip, on: usize) -> Element<Msg> {
    let Grip::Corner(across, down) = grip else { return column() };
    let x = if across == Edge::Left { area.x } else { area.right() };
    let y = if down == Edge::Top { area.y } else { area.bottom() };
    let handle = column()
        .key(format!("corner-{across:?}-{down:?}"))
        .justify(Justify::Center)
        .align(Align::Center)
        .decorative()
        .child(knob(theme));
    at(gripped(handle, on, grip), Rect::new(x - REACH * 0.5, y - REACH * 0.5, REACH, REACH))
}

fn beside(area: &Rect, own: Size, screen: Size, gap: f32) -> Rect {
    let x = (area.center().x - own.width * 0.5).min(screen.width - own.width - GAP).max(GAP);
    let y = if area.bottom() + gap + own.height <= screen.height - GAP {
        area.bottom() + gap
    } else if area.y - gap - own.height - TAG.height >= GAP {
        area.y - gap - own.height - TAG.height
    } else {
        area.bottom() - gap - own.height
    };
    Rect::new(x, y, own.width, own.height)
}

fn tag(theme: &Theme, area: &Rect, on: &Display) -> Element<Msg> {
    let pixels = on.pixels_of(area);
    let y = if area.y - TAG.height - 8.0 >= 4.0 { area.y - TAG.height - 8.0 } else { area.y + 8.0 };
    let x = area.x.min(on.logical().width - TAG.width - 4.0).max(4.0);
    let label = row()
        .key("size")
        .justify(Justify::Center)
        .align(Align::Center)
        .radius(6)
        .background(theme.background.with_alpha(0.92))
        .child(text(format!("{} \u{d7} {}", pixels.width, pixels.height)).font_size(13).weight(600).color(theme.text));
    at(label, Rect::new(x, y, TAG.width, TAG.height))
}

fn bar(theme: &Theme) -> Element<Msg> {
    row()
        .key("toolbar")
        .pad_xy(10, 0)
        .gap(8)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(Paint { radius: 12.0, ..theme.boxed(theme.background, theme.line) })
        .blocks_pointer(true)
        .role(Role::Group)
        .label("Tools")
}

fn next_display(app: &App, theme: &Theme) -> Option<Element<Msg>> {
    let several = app.displays.len() > 1;
    several.then(|| icon_text_button(theme, "next", Glyph::Next, "Next display", Some(Msg::NextDisplay)))
}

fn area_tools(app: &App, theme: &Theme, ready: bool) -> Element<Msg> {
    let name = match app.kind {
        Kind::Picture => "Take picture",
        Kind::Gif => "Record GIF",
    };
    let go = button(theme, name, Tone::Primary).height(30).key("confirm").autofocus();
    let go = if ready { go.on_press(Msg::Confirm) } else { go.disabled(true) };
    let cancel = button(theme, "Cancel", Tone::Plain).height(30).key("cancel").on_press(Msg::Cancel);
    bar(theme).child(go).child(next_display(app, theme)).child(cancel)
}

fn advice(theme: &Theme, title: &str, more: &str) -> Element<Msg> {
    column()
        .key("advice")
        .focusable(true)
        .autofocus()
        .role(Role::Group)
        .label(format!("{title}, {more}"))
        .pad_xy(22, 16)
        .gap(6)
        .align(Align::Center)
        .paint(Paint { radius: 12.0, ..theme.boxed(theme.background.with_alpha(0.92), theme.line) })
        .child(words(theme, title).font_size(17).weight(600))
        .child(small(theme, more))
}

fn middle(child: Element<Msg>, size: Size) -> Element<Msg> {
    let holder = column().justify(Justify::Center).align(Align::Center).child(child);
    at(holder, Rect::new(0.0, 0.0, size.width, size.height))
}

fn arrows(element: Element<Msg>) -> Element<Msg> {
    let ways = [(Key::Left, -1, 0), (Key::Right, 1, 0), (Key::Up, 0, -1), (Key::Down, 0, 1)];
    ways.into_iter().fold(element, |element, (key, across, down)| {
        let (far_across, far_down) = (across * BIG_STEP, down * BIG_STEP);
        element
            .shortcut(Shortcut::new(key), Msg::Nudge(across, down))
            .shortcut(Shortcut::new(key).shift(), Msg::Nudge(far_across, far_down))
            .shortcut(Shortcut::new(key).alt(), Msg::Grow(across, down))
            .shortcut(Shortcut::new(key).alt().shift(), Msg::Grow(far_across, far_down))
    })
}

pub fn select_area(app: &App, theme: &Theme, index: usize, chosen: usize, selection: &Selection) -> Element<Msg> {
    let Some(on) = app.displays.get(index) else { return column() };
    let size = on.logical();
    let whole = Rect::new(0.0, 0.0, size.width, size.height);
    let here = selection.area().filter(|_| index == chosen);
    let shade = if here.is_some() { FAINT } else { SHADE };
    let backdrop = at(gripped(column().key("backdrop").background(shade), index, Grip::New), whole);
    let own = Size::new(TOOLBAR.width + if app.displays.len() > 1 { NEXT } else { 0.0 }, TOOLBAR.height);
    let screen = arrows(stack())
        .key("select")
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .focus_scope()
        .on_back(Msg::Cancel)
        .role(Role::Dialog)
        .label("Choose an area")
        .child(backdrop);
    let Some(area) = here else {
        if selection.area().is_some() {
            return screen;
        }
        let low = Rect::new(whole.center().x, size.height - TOOLBAR.height - 60.0, 0.0, 0.0);
        let more = "or press an arrow key to start in the middle. Escape cancels.";
        return screen
            .child(middle(advice(theme, "Drag over what you want", more), size))
            .child(at(area_tools(app, theme, false), beside(&low, own, size, 0.0)));
    };
    let inside = column()
        .key("area")
        .border(1.0, theme.accent)
        .focusable(true)
        .on_key(|key| (key == Key::Enter).then_some(Msg::Confirm))
        .role(Role::Group)
        .label("Chosen area. Arrow keys move it, and with Alt resize it.");
    let tools = (!selection.dragging()).then(|| at(area_tools(app, theme, true), beside(&area, own, size, GAP)));
    screen
        .children(shades(&area, size))
        .child(at(gripped(inside, index, Grip::Move), area))
        .children(Edge::ALL.map(|edge| edge_handle(theme, &area, edge, index, on.scale)))
        .children(Grip::CORNERS.map(|grip| corner_handle(theme, &area, grip, index)))
        .child(tag(theme, &area, on))
        .child(tools)
}

pub fn choose_window(app: &App, theme: &Theme, index: usize, lit: Option<u32>) -> Element<Msg> {
    let theme = *theme;
    let here = app.windows_on(index);
    let named = lit.and_then(|id| here.iter().find(|(window, _)| window.id == id)).map(|(window, _)| window.name());
    let nothing = here.is_empty();
    let one = |(window, rect): (&WindowInfo, Rect)| {
        let id = window.id;
        let tint = |alpha: f32, edge: f32| Paint {
            radius: 10.0,
            ..theme.boxed(theme.accent.with_alpha(alpha), theme.accent.with_alpha(edge))
        };
        let face = column()
            .key(format!("window-{id}"))
            .paint(tint(0.05, 0.45))
            .hovered(|_| Paint { border: theme.focused(tint(0.0, 0.0)).border, ..tint(0.4, 1.0) })
            .focused(|_| Paint { border: theme.focused(tint(0.0, 0.0)).border, ..tint(0.4, 1.0) })
            .on_hover(move |over| Msg::Lit(id, over))
            .on_focus(move |over| Msg::Lit(id, over))
            .on_press(Msg::Chosen(id))
            .role(Role::Button)
            .label(window.name());
        at(face, rect)
    };
    // The front window is listed first and drawn last.
    let windows: Vec<Element<Msg>> = here.into_iter().rev().map(one).collect();
    let said = named.unwrap_or_else(|| "Press the window you want".to_owned());
    let cancel = button(&theme, "Cancel", Tone::Plain).height(30).key("cancel").on_press(Msg::Cancel);
    let tools =
        bar(&theme).child(words(&theme, said).truncate().max_width(300)).child(next_display(app, &theme)).child(cancel);
    let dock = column()
        .absolute()
        .align_x(Align::Center)
        .align_y(Align::End)
        .margin(Insets { bottom: 60.0, ..Insets::ZERO })
        .child(tools.height(TOOLBAR.height));
    let empty = nothing.then(|| {
        column().absolute().center_self().child(advice(&theme, "No windows on this display", "Escape goes back."))
    });
    stack()
        .key("windows")
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .background(SHADE)
        .blocks_pointer(true)
        .focus_scope()
        .on_back(Msg::Cancel)
        .role(Role::Dialog)
        .label("Choose a window")
        .children(windows)
        .child(empty)
        .child(dock)
}
