use guipui::access::Role;
use guipui::component::{Action, Cx, IntoAction, component};
use guipui::element::{Element, column, painted, row, stack, wrap};
use guipui::event::{Direction, PointerPhase};
use guipui::geometry::{Insets, Point};
use guipui::paint::canvas::Painter;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Length};
use guipui_widgets::controls::field;
use guipui_widgets::menu::popup;
use guipui_widgets::theme::{Theme, theme};

use super::parts::small;
use crate::app::fields::Picking;
use crate::app::{App, Msg};
use crate::gradient::Gradient;
use crate::operate::painting::Channel;
use crate::values::Ink;

const WIDTH: f32 = 212.0;
const SQUARE: f32 = 140.0;
const STRIP: f32 = 16.0;
const SWATCHES: [u32; 16] = [
    0x00_0000, 0x4b_5563, 0x9c_a3af, 0xff_ffff, 0xef_4444, 0xf9_7316, 0xfa_cc15, 0x84_cc16, 0x22_c55e, 0x14_b8a6,
    0x0e_a5e9, 0x5b_8def, 0x63_66f1, 0xa8_55f7, 0xec_4899, 0x92_400e,
];

fn each_pixel(painter: &mut Painter, ink: impl Fn(f64, f64) -> Ink) {
    let pixels = painter.pixels();
    let (width, height) = (pixels.width.max(1), pixels.height.max(1));
    for (index, pixel) in pixels.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (index as u32 % width, index as u32 / width);
        let ink = ink((f64::from(x) + 0.5) / f64::from(width), (f64::from(y) + 0.5) / f64::from(height));
        *pixel = [ink.red, ink.green, ink.blue, 255];
    }
}

fn on_checks(ink: Ink, x: f64, y: f64) -> Ink {
    let paper = if ((x / 5.0) as i64 + (y / 5.0) as i64) % 2 == 0 { 255.0 } else { 200.0 };
    let mix = |channel: u8| (f64::from(channel) * ink.alpha + paper * (1.0 - ink.alpha)).round() as u8;
    Ink::rgb(mix(ink.red), mix(ink.green), mix(ink.blue))
}

fn paint_shades(painter: &mut Painter, hue: &f64) {
    each_pixel(painter, |across, down| Ink::from_hsv([*hue, across, 1.0 - down], 1.0));
}

fn paint_hues(painter: &mut Painter, _: &()) {
    each_pixel(painter, |across, _| Ink::from_hsv([across, 1.0, 1.0], 1.0));
}

#[derive(Clone, Copy, PartialEq)]
struct Solid(Ink);

fn paint_alphas(painter: &mut Painter, Solid(ink): &Solid) {
    let size = painter.size();
    each_pixel(painter, |across, down| {
        on_checks(Ink { alpha: across, ..*ink }, across * f64::from(size.width), down * f64::from(size.height))
    });
}

fn paint_solid(painter: &mut Painter, Solid(ink): &Solid) {
    let size = painter.size();
    each_pixel(painter, |across, down| on_checks(*ink, across * f64::from(size.width), down * f64::from(size.height)));
}

fn paint_gradient(painter: &mut Painter, gradient: &Gradient) {
    let size = painter.size();
    each_pixel(painter, |across, down| {
        on_checks(gradient.ink_at(across), across * f64::from(size.width), down * f64::from(size.height))
    });
}

const RING: f32 = 2.0;

fn opaque(ink: Ink) -> Color {
    Color::hex(u32::from_be_bytes([0, ink.red, ink.green, ink.blue]))
}

fn knob(across: f32, down: f32, width: f32, height: f32, fill: Color) -> Element<Msg> {
    let side = 14.0;
    let ring = |width: f32, color: Color| Some(Border { width, colors: Sides::all(color) });
    let place = |along: f32, whole: f32| RING + (along * whole - side / 2.0).clamp(-RING, whole - side + RING);
    column()
        .absolute()
        .align_x(Align::Start)
        .align_y(Align::Start)
        .size(side, side)
        .margin(Insets { left: place(across, width), top: place(down, height), ..Insets::ZERO })
        .paint(Paint { border: ring(1.0, Color::BLACK.with_alpha(0.6)), radius: side / 2.0, ..Paint::default() })
        .child(column().size(side - 2.0, side - 2.0).paint(Paint {
            background: Some(fill),
            border: ring(2.0, Color::WHITE),
            radius: side / 2.0 - 1.0,
            ..Paint::default()
        }))
        .decorative()
}

fn slide(
    theme: &Theme,
    name: &str,
    size: (f32, f32),
    place: (f64, Option<f64>),
    look: (Element<Msg>, Ink),
    set: impl Fn(f64, f64) -> Msg + Clone + Send + Sync + 'static,
) -> Element<Msg> {
    let theme = *theme;
    let (width, height) = size;
    let (across, down) = place;
    let nudge = set.clone();
    let clear = Border { width: 2.0, colors: Sides::all(theme.focus.with_alpha(0.0)) };
    stack()
        .size(width + RING * 2.0, height + RING * 2.0)
        .paint(Paint { border: Some(clear), radius: 3.0, ..Paint::default() })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Crosshair)
        .focusable(true)
        .role(Role::Slider)
        .label(name)
        .value(across as f32)
        .on_pointer(move |event| {
            let part = |at: f32, whole: f32| f64::from(((at - RING) / whole).clamp(0.0, 1.0));
            let moved = set(part(event.local.x, width), part(event.local.y, height));
            (event.phase != PointerPhase::Up).then_some(moved)
        })
        .on_nav(move |direction| {
            let (x, y) = match direction {
                Direction::Left => (-0.02, 0.0),
                Direction::Right => (0.02, 0.0),
                Direction::Up if down.is_some() => (0.0, -0.02),
                Direction::Down if down.is_some() => (0.0, 0.02),
                _ => return None,
            };
            Some(nudge((across + x).clamp(0.0, 1.0), (down.unwrap_or(0.5) + y).clamp(0.0, 1.0)))
        })
        .child(look.0.size(width, height).decorative())
        .child(knob(across as f32, down.unwrap_or(0.5) as f32, width, height, opaque(look.1)))
}

#[derive(Clone, PartialEq)]
struct HexProps {
    ink: Ink,
}

fn hex(cx: &mut Cx, props: &HexProps) -> Element<Msg> {
    let theme = theme(cx);
    let old = props.ink;
    let draft = cx.state("draft", || None::<String>);
    let set = draft.setter();
    let written = draft.get().clone().unwrap_or_else(|| old.hex());
    let typed = draft.get().as_ref().and_then(|typed| {
        let typed = typed.trim();
        Ink::parse(typed).or_else(|| Ink::parse(&format!("#{typed}")))
    });
    let settle = move || {
        let clear = set.set(None).into_action();
        match typed {
            Some(ink) => {
                // A plain colour typed in keeps the opacity there was.
                let ink = Ink { alpha: if ink.alpha < 1.0 { ink.alpha } else { old.alpha }, ..ink };
                Action::Batch(vec![clear, Action::Send(Msg::SetInk { ink, shade: ink.hsv() })])
            }
            None => clear,
        }
    };
    let submit = settle();
    field(&theme, written)
        .key("hex")
        .expand(1)
        .label("Colour as text")
        .hint("Any CSS colour, such as #ff8800 or teal")
        .on_change(move |text: &str| set.set(Some(text.to_owned())))
        .on_submit(submit)
        .on_focus(move |focused| if focused { Action::Nothing } else { settle() })
}

fn picker(theme: &Theme, picking: Picking, ink: Ink) -> Element<Msg> {
    let [hue, saturation, value] = picking.shade;
    let alpha = ink.alpha;
    let send = move |shade: [f64; 3], alpha: f64| Msg::SetInk { ink: Ink::from_hsv(shade, alpha), shade };
    let edge = theme.line;
    let swatch = |hex: u32| {
        let [_, red, green, blue] = hex.to_be_bytes();
        let ink = Ink { alpha, ..Ink::rgb(red, green, blue) };
        column()
            .size(20, 20)
            .paint(Paint { background: Some(Color::hex(hex)), radius: 4.0, ..theme.boxed(Color::hex(hex), edge) })
            .focused(|paint| theme.focused(paint))
            .cursor(Cursor::Pointer)
            .on_press(Msg::SetInk { ink, shade: ink.hsv() })
            .label(format!("Colour {}", ink.hex()))
    };
    let depth = if theme.background.red < 0.5 { 0.5 } else { 0.18 };
    let percent = small(theme, format!("{}%", (alpha * 100.0).round()), theme.muted);
    let body = column()
        .key("picker")
        .role(Role::Dialog)
        .label("Pick a colour")
        .pad(12)
        .gap(10)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(Color::BLACK.with_alpha(depth), Point::new(0.0, 8.0), 20.0)
        .child(slide(
            theme,
            "Saturation and brightness",
            (WIDTH, SQUARE),
            (saturation, Some(1.0 - value)),
            (painted(hue, paint_shades), ink),
            move |across, down| send([hue, across, 1.0 - down], alpha),
        ))
        .child(slide(
            theme,
            "Hue",
            (WIDTH, STRIP),
            (hue, None),
            (painted((), paint_hues), Ink::from_hsv([hue, 1.0, 1.0], 1.0)),
            move |across, _| send([across.min(0.9999), saturation, value], alpha),
        ))
        .child(slide(
            theme,
            "Opacity",
            (WIDTH, STRIP),
            (alpha, None),
            (painted(Solid(ink), paint_alphas), ink),
            move |across, _| send([hue, saturation, value], (across * 100.0).round() / 100.0),
        ))
        .child(row().gap(8).align(Align::Center).child(component(hex, HexProps { ink }).expand(1)).child(percent))
        .child(wrap().width(WIDTH + RING * 2.0).gap(8).children(SWATCHES.map(swatch)));
    popup(body, Float::left().gap(10), Msg::Pick(None))
}

pub fn well(theme: &Theme, app: &App, channel: Channel, stop: Option<usize>, ink: Ink, name: &str) -> Element<Msg> {
    let theme = *theme;
    let open = app.picking.filter(|picking| (picking.channel, picking.stop) == (channel, stop));
    let press = Msg::Pick(match open {
        Some(_) => None,
        None => Some(Picking { channel, stop, shade: ink.hsv() }),
    });
    stack()
        .key(format!("well-{channel:?}-{}", stop.map_or("all".to_owned(), |stop| stop.to_string())))
        .size(36, theme.control - 4.0)
        .pad(2)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(press)
        .role(Role::Button)
        .label(format!("{name} {}", ink.hex()))
        .hint(name)
        .expanded(open.is_some())
        .child(painted(Solid(ink), paint_solid).size(Length::Fill(1.0), Length::Fill(1.0)).decorative())
        .child(open.map(|picking| picker(&theme, picking, ink)))
}

pub fn gradient_bar(gradient: &Gradient) -> Element<Msg> {
    let plain = Gradient { stops: gradient.stops.clone(), ..Gradient::linear(Ink::BLACK, Ink::BLACK) };
    painted(plain, paint_gradient).width(Length::Fill(1.0)).height(18).label("Colours of the gradient")
}
