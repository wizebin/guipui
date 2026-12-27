use guipui::access::Role;
use guipui::element::{Element, column, painted, row, stack, wrap};
use guipui::event::{Direction, PointerEvent, PointerPhase};
use guipui::geometry::{Insets, Point, Rect};
use guipui::paint::canvas::Painter;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Length};
use guipui_widgets::controls::field;

use crate::app::{App, Msg};
use crate::color::{Shade, to_hex};
use crate::view::THEME;
use crate::view::controls::heading;

const WIDTH: f32 = 224.0;
const SQUARE_HEIGHT: f32 = 130.0;
const NUDGE: f32 = 0.04;

pub fn shown([red, green, blue]: [u8; 3]) -> Color {
    Color::srgb(f32::from(red) / 255.0, f32::from(green) / 255.0, f32::from(blue) / 255.0)
}

fn paint_square(painter: &mut Painter, hue: &f32) {
    let pixels = painter.pixels();
    let (width, height) = (pixels.width.max(1), pixels.height.max(1));
    for (index, pixel) in pixels.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (index as u32 % width, index as u32 / width);
        let saturation = (x as f32 + 0.5) / width as f32;
        let value = 1.0 - (y as f32 + 0.5) / height as f32;
        let [red, green, blue] = Shade { hue: *hue, saturation, value }.rgb();
        *pixel = [red, green, blue, 255];
    }
}

fn paint_hues(painter: &mut Painter, _: &()) {
    let size = painter.size();
    let steps = (size.width * painter.scale()) as u32;
    for step in 0..steps {
        let hue = (step as f32 + 0.5) / steps as f32;
        let color = shown(Shade { hue, saturation: 1.0, value: 1.0 }.rgb());
        let width = 1.0 / painter.scale();
        painter.rect(Rect::new(step as f32 * width, 0.0, width, size.height), 0.0, color);
    }
}

fn knob(x: f32, y: f32, side: f32, color: [u8; 3]) -> Element<Msg> {
    column()
        .size(side, side)
        .absolute()
        .align_x(Align::Start)
        .align_y(Align::Start)
        .margin(Insets { left: x - side * 0.5, top: y - side * 0.5, ..Insets::ZERO })
        .radius(side * 0.5)
        .background(shown(color))
        .border(2, Color::WHITE)
        .soft_shadow(Color::BLACK.with_alpha(0.6), Point::ZERO, 3)
        .decorative()
}

fn focus_edge(element: Element<Msg>) -> Element<Msg> {
    let clear = Border { width: 2.0, colors: Sides::all(THEME.focus.with_alpha(0.0)) };
    element
        .paint(Paint { border: Some(clear), radius: THEME.radius, ..Paint::default() })
        .focused(|paint| THEME.focused(paint))
        .pad(4)
        .margin(Insets::symmetric(-4.0, 0.0))
        .cursor(Cursor::Crosshair)
        .focusable(true)
}

fn along(event: &PointerEvent) -> (f32, f32) {
    let share = |at: f32, length: f32| ((at - 4.0) / (length - 8.0).max(1.0)).clamp(0.0, 1.0);
    (share(event.local.x, event.size.width), share(event.local.y, event.size.height))
}

fn square(shade: Shade) -> Element<Msg> {
    let picture = painted(shade.hue, paint_square).size(WIDTH, SQUARE_HEIGHT);
    let holder = stack().size(WIDTH, SQUARE_HEIGHT).child(picture).child(knob(
        shade.saturation * WIDTH,
        (1.0 - shade.value) * SQUARE_HEIGHT,
        14.0,
        shade.rgb(),
    ));
    focus_edge(stack().key("shade"))
        .role(Role::Slider)
        .label("Saturation and brightness")
        .value(shade.saturation)
        .on_pointer(|event: &PointerEvent| {
            let (x, y) = along(event);
            (event.phase != PointerPhase::Up).then_some(Msg::Square { saturation: x, value: 1.0 - y })
        })
        .on_nav(move |direction| {
            let (across, up) = match direction {
                Direction::Left => (-NUDGE, 0.0),
                Direction::Right => (NUDGE, 0.0),
                Direction::Up => (0.0, NUDGE),
                Direction::Down => (0.0, -NUDGE),
            };
            Some(Msg::Square {
                saturation: (shade.saturation + across).clamp(0.0, 1.0),
                value: (shade.value + up).clamp(0.0, 1.0),
            })
        })
        .child(holder)
}

fn hues(shade: Shade) -> Element<Msg> {
    let pure = Shade { saturation: 1.0, value: 1.0, ..shade };
    let holder = stack().size(WIDTH, 14).child(painted((), paint_hues).size(WIDTH, 14)).child(knob(
        shade.hue * WIDTH,
        7.0,
        16.0,
        pure.rgb(),
    ));
    focus_edge(stack().key("hue"))
        .role(Role::Slider)
        .label("Hue")
        .value(shade.hue)
        .on_pointer(|event: &PointerEvent| (event.phase != PointerPhase::Up).then(|| Msg::Hue(along(event).0)))
        .on_nav(move |direction| match direction {
            Direction::Left => Some(Msg::Hue((shade.hue - NUDGE).max(0.0))),
            Direction::Right => Some(Msg::Hue(shade.hue + NUDGE)),
            _ => None,
        })
        .child(holder)
}

fn swatch(color: [u8; 3]) -> Element<Msg> {
    let edge = Border { width: 1.0, colors: Sides::all(THEME.muted.with_alpha(0.5)) };
    let paint = Paint { background: Some(shown(color)), border: Some(edge), radius: 4.0, ..Paint::default() };
    let name = to_hex(color);
    column()
        .size(22, 22)
        .paint(paint)
        .hovered(|paint| Paint { border: Some(Border { width: 2.0, colors: Sides::all(Color::WHITE) }), ..paint })
        .focused(|paint| THEME.focused(paint))
        .cursor(Cursor::Pointer)
        .role(Role::Button)
        .label(format!("Use {name}"))
        .hint(name)
        .on_press(Msg::Color(color))
}

pub fn panel(app: &App) -> Element<Msg> {
    let color = app.color();
    let current = column().size(30, 30).radius(6).background(shown(color)).border(1, THEME.muted.with_alpha(0.5));
    let code = field(&THEME, app.hex())
        .key("hex")
        .width(96)
        .label("Colour code")
        .on_change(|text: &str| Msg::HexTyped(text.to_owned()))
        .on_submit(Msg::HexDone)
        .on_focus(|focused| (!focused).then_some(Msg::HexDone));
    column()
        .width(Length::Fill(1.0))
        .pad(12)
        .gap(10)
        .role(Role::Group)
        .label("Colour")
        .child(square(app.shade))
        .child(hues(app.shade))
        .child(row().gap(8).align(Align::Center).child(current.decorative()).child(code))
        .child(heading("Recent"))
        .child(wrap().gap(6).children(app.recent.iter().map(|color| swatch(*color))))
}
