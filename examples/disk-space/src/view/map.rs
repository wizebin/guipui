use guipui::access::Role;
use guipui::element::{Element, column, painted, row, stack, text};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::{Insets, Point, Rect};
use guipui::paint::{Color, Paint};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_widgets::controls::{Tone, button};

use crate::app::{App, Loaded, Msg};
use crate::shade::{Shading, shade};
use crate::tree::NodeIndex;
use crate::treemap::{Frame, Tile};
use crate::view::{small, strong};
use crate::words;

const MOST_CRUMBS: usize = 6;
const TWO_LINES: f32 = 42.0;

pub fn map_side(app: &App, loaded: &Loaded) -> Element<Msg> {
    column().height(Length::Fill(1.0)).expand(1).width(0).child(crumbs(app, loaded)).child(map(app, loaded))
}

fn crumbs(app: &App, loaded: &Loaded) -> Element<Msg> {
    let theme = app.look.theme;
    let line = loaded.tree.line_to(loaded.zoom);
    let hidden = line.len().saturating_sub(MOST_CRUMBS);
    let shown = line.iter().enumerate().filter(|(place, _)| *place == 0 || *place > hidden);
    let mut bar = row()
        .key("crumbs")
        .width(Length::Fill(1.0))
        .height(38)
        .shrink(0)
        .pad_xy(8, 0)
        .gap(2)
        .align(Align::Center)
        .background(theme.surface)
        .clip();
    for (place, node) in shown {
        if place > 0 {
            bar = bar.child(small(app, if place == hidden + 1 && hidden > 0 { "/ ... /" } else { "/" }));
        }
        bar = bar.child(crumb(app, loaded, *node, place + 1 == line.len()));
    }
    let total = loaded.arranged.total(&loaded.tree, loaded.zoom);
    bar.child(small(app, format!("{}, {}", words::size(total.bytes), words::files(total.files))).pad_xy(8, 0))
        .child(column().expand(1))
        .child((line.len() > 1).then(|| {
            button(&theme, "Zoom out", Tone::Quiet).key("zoom-out").height(28).shrink(0).on_press(Msg::ZoomOut)
        }))
}

fn crumb(app: &App, loaded: &Loaded, node: NodeIndex, last: bool) -> Element<Msg> {
    let theme = app.look.theme;
    let name = loaded.tree.name(node);
    row()
        .key(format!("crumb-{}", loaded.tree.path_from_root(node)))
        .height(26)
        .pad_xy(7, 0)
        .radius(5)
        .align(Align::Center)
        .hovered(|paint| Paint { background: Some(theme.accent.with_alpha(0.16)), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(Msg::Zoom(node))
        .role(Role::Button)
        .label(format!("Zoom to {name}"))
        .selected(last)
        .child(
            if last { strong(name, 13.0) } else { text(name).font_size(13) }
                .color(if last { theme.text } else { theme.muted })
                .truncate_middle()
                .max_width(200),
        )
}

fn over(rect: Rect) -> Element<Msg> {
    column()
        .absolute()
        .align_x(Align::Start)
        .align_y(Align::Start)
        .margin(Insets { left: rect.x, top: rect.y, ..Insets::ZERO })
        .size(rect.width, rect.height)
}

fn map(app: &App, loaded: &Loaded) -> Element<Msg> {
    let look = app.look;
    let map = &loaded.map;
    let shading = Shading { map: map.clone(), colors: loaded.colors.clone(), gap: look.gap, frames: look.frames };
    let press = |event: &PointerEvent| (event.phase == PointerPhase::Down).then_some(Msg::PressMap(event.local));
    let (folder, selected) = (loaded.tree.name(loaded.zoom), loaded.tree.name(loaded.selected));
    let size = words::size(loaded.arranged.size(&loaded.tree, loaded.selected));
    let holder = stack()
        .key("map")
        .width(Length::Fill(1.0))
        .expand(1)
        .height(0)
        .clip()
        .focusable(true)
        .on_pointer(press)
        .on_move(|event: &PointerEvent| Msg::PointAt(Some(event.local)))
        .on_hover(|over| (!over).then_some(Msg::PointAt(None)))
        .on_context(Msg::MenuOnMap)
        .on_nav(|direction| Some(Msg::Step(direction)))
        .role(Role::Image)
        .label(format!("Map of {folder}. Selected: {selected}, {size}"));
    if map.tiles.is_empty() {
        let nothing = small(app, "Nothing here takes up any space.");
        return holder.child(
            column()
                .size(Length::Fill(1.0), Length::Fill(1.0))
                .justify(Justify::Center)
                .align(Align::Center)
                .child(nothing),
        );
    }
    let outline = |rect: Rect, width: f32, color: Color| over(rect).border(width, color).decorative();
    let selected = loaded.selected_rect.filter(|_| loaded.selected != loaded.zoom);
    holder
        .child(painted(shading, shade).size(Length::Fill(1.0), Length::Fill(1.0)).decorative())
        .children(map.frames.iter().map(|frame| frame_label(app, loaded, frame)))
        .children(map.labelled.iter().map(|place| tile_label(loaded, &map.tiles[*place], loaded.colors[*place])))
        .child(loaded.pointed_at.map(|(_, rect)| outline(rect, 1.5, look.theme.text.with_alpha(0.8))))
        .child(selected.map(|rect| {
            let grown = Rect::new(rect.x - 1.0, rect.y - 1.0, rect.width + 2.0, rect.height + 2.0);
            outline(grown, 4.0, Color::BLACK.with_alpha(0.75)).child(outline_inside(grown))
        }))
}

fn outline_inside(rect: Rect) -> Element<Msg> {
    let inset = 1.0;
    column()
        .absolute()
        .align_x(Align::Start)
        .align_y(Align::Start)
        .margin(Insets::all(inset))
        .size((rect.width - inset * 2.0).max(0.0), (rect.height - inset * 2.0).max(0.0))
        .border(2, Color::WHITE)
}

fn frame_label(app: &App, loaded: &Loaded, frame: &Frame) -> Element<Msg> {
    let theme = app.look.theme;
    let lit = loaded.highlight.as_ref().is_none_or(|highlight| highlight.is_lit(frame.node));
    let ink = if lit { theme.text } else { theme.muted };
    let header = frame.header();
    let size = words::size(loaded.arranged.size(&loaded.tree, frame.node));
    let room_for_size = header.width > 140.0;
    over(header).decorative().child(
        row()
            .size(header.width, header.height)
            .pad_xy(6, 0)
            .gap(6)
            .align(Align::Center)
            .child(strong(loaded.tree.name(frame.node), 11.5).color(ink).truncate_middle().expand(1).width(0))
            .child(room_for_size.then(|| text(size).font_size(11).color(theme.muted).shrink(0))),
    )
}

fn tile_label(loaded: &Loaded, tile: &Tile, [red, green, blue]: [f32; 3]) -> Element<Msg> {
    let [red_light, green_light, blue_light, _] = Color::srgb(red, green, blue).linear_premultiplied();
    let light = red_light * 0.2126 + green_light * 0.7152 + blue_light * 0.0722;
    let (ink, behind) = if light > 0.3 { (Color::BLACK, Color::WHITE) } else { (Color::WHITE, Color::BLACK) };
    let shadow = |label: Element<Msg>| label.shadow(behind.with_alpha(0.35), Point::new(0.0, 1.0));
    let size = words::size(loaded.arranged.size(&loaded.tree, tile.node));
    let name = strong(loaded.tree.name(tile.node), 11.5).color(ink).truncate_middle();
    over(tile.rect)
        .decorative()
        .pad_xy(7, 5)
        .gap(1)
        .clip()
        .child(shadow(name))
        .child((tile.rect.height > TWO_LINES).then(|| shadow(text(size).font_size(11).color(ink.with_alpha(0.85)))))
}
