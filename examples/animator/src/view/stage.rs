use guipui::access::Role;
use guipui::element::{Element, column, painted, stack};
use guipui::event::{Direction, PointerEvent, ScrollEvent};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::canvas::Painter;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Length};

use crate::app::{App, Jump, Msg, Tool};
use crate::resample::{Taps, resample};
use crate::stage::SharedStage;
use crate::view::{CANVAS, STAGE, THEME};

/// The stage is shown in squares this many points a side, so a line only sends the few it touched to the screen.
pub const SQUARE: f32 = 128.0;

#[derive(Clone, PartialEq)]
struct Square {
    stage: SharedStage,
    changed: u64,
    from: Point,
    zoom: f32,
}

fn paint_square(painter: &mut Painter, square: &Square) {
    let step = 1.0 / (square.zoom * painter.scale());
    let pixels = painter.pixels();
    let stage = square.stage.lock();
    let across = Taps::new(square.from.x, step, pixels.width, stage.picture.width);
    let down = Taps::new(square.from.y, step, pixels.height, stage.picture.height);
    let width = pixels.width as usize;
    let places = pixels.data.as_chunks_mut::<4>().0;
    // The stage is opaque, so these are straight colours too.
    resample(&stage.picture, &across, &down, |x, y, pixel| places[y * width + x] = pixel);
}

fn squares(app: &App) -> Vec<Element<Msg>> {
    let size = app.stage_size;
    let corner = app.camera.corner(size);
    let (columns, rows) = ((size.width / SQUARE).ceil() as i32, (size.height / SQUARE).ceil() as i32);
    let stage = app.stage.lock();
    let canvas = Rect::new(
        corner.x,
        corner.y,
        app.document.size.width as f32 * app.camera.zoom,
        app.document.size.height as f32 * app.camera.zoom,
    );
    let mut squares = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let place = Point::new(column as f32 * SQUARE, row as f32 * SQUARE);
            if !canvas.intersects(&Rect::new(place.x, place.y, SQUARE, SQUARE)) {
                continue;
            }
            let square = Square {
                stage: app.stage.clone(),
                changed: stage.stamp(&app.under(place, Size::new(SQUARE, SQUARE))),
                from: app.camera.to_canvas(size, place),
                zoom: app.camera.zoom,
            };
            squares.push(
                painted(square, paint_square)
                    .key(format!("square-{column}-{row}"))
                    .size(SQUARE, SQUARE)
                    .absolute()
                    .align_x(Align::Start)
                    .align_y(Align::Start)
                    .margin(Insets { left: place.x, top: place.y, ..Insets::ZERO }),
            );
        }
    }
    squares
}

fn ring(app: &App) -> Option<Element<Msg>> {
    let at = app.hover.filter(|_| matches!(app.tool, Tool::Pen | Tool::Eraser) && !app.grabbing)?;
    let side = (app.size() * app.camera.zoom).max(3.0);
    let ring = |grow: f32, color: Color| {
        let side = side + grow * 2.0;
        column()
            .size(side, side)
            .absolute()
            .align_x(Align::Start)
            .align_y(Align::Start)
            .margin(Insets { left: at.x - side * 0.5, top: at.y - side * 0.5, ..Insets::ZERO })
            .radius(side * 0.5)
            .border(1, color)
            .decorative()
    };
    Some(
        stack()
            .key("ring")
            .size(Length::Fill(1.0), Length::Fill(1.0))
            .child(ring(1.0, Color::WHITE.with_alpha(0.7)))
            .child(ring(0.0, Color::BLACK.with_alpha(0.7))),
    )
}

pub fn stage(app: &App) -> Element<Msg> {
    let cursor = match app.tool {
        _ if app.grabbing => Cursor::Grab,
        Tool::Hand => Cursor::Grab,
        _ => Cursor::Crosshair,
    };
    let ground = THEME.background.mix(Color::BLACK, 0.25);
    let clear = Border { width: 2.0, colors: Sides::all(THEME.focus.with_alpha(0.0)) };
    let label = format!("Canvas, frame {} of {}", app.frame + 1, app.document.frames.len());
    let view = stack()
        .key(STAGE)
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .clip()
        .cursor(cursor)
        .on_pointer(|event: &PointerEvent| Msg::Pointer(*event))
        .on_move(|event: &PointerEvent| Msg::Hover(Some(event.local)))
        .on_hover(|over| (!over).then_some(Msg::Hover(None)))
        .on_scroll(|event: &ScrollEvent| Msg::Scrolled(*event))
        .children(squares(app))
        .child(ring(app));
    // The squares would hide a focus border of their own parent's.
    stack()
        .key(CANVAS)
        .expand(1)
        .height(Length::Fill(1.0))
        .pad(2)
        .paint(Paint { background: Some(ground), border: Some(clear), ..Paint::default() })
        .focused(|paint| THEME.focused(paint))
        .focusable(true)
        .role(Role::Image)
        .label(label)
        .on_nav(|direction| match direction {
            Direction::Left => Some(Msg::Jump(Jump::Back)),
            Direction::Right => Some(Msg::Jump(Jump::On)),
            _ => None,
        })
        .child(view)
}
