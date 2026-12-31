//! A square, a strip of hues and a code.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, painted, row, stack};
use guipui::event::{Direction, PointerEvent, PointerPhase};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::canvas::Painter;
use guipui::paint::raster::{coverage, rounded_rect_distance};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::Align;

use crate::controls::field;
use crate::hsv::{Hsv, hex, parse_hex};
use crate::theme::{Theme, theme};
use crate::words::words;

const SQUARE: Size = Size::new(232.0, 140.0);
const STRIP: Size = Size::new(232.0, 16.0);
const KNOB: f32 = 14.0;
const CORNER: f32 = 5.0;
const NUDGE: f32 = 0.04;
const ALIKE: f32 = 1.0 / 512.0;

fn paint_square(painter: &mut Painter, hue: &f32) {
    shade_all(painter, 1.0, |across| Hsv { hue: *hue, saturation: across, value: 1.0 }.color());
}

fn paint_strip(painter: &mut Painter, _deps: &()) {
    shade_all(painter, 0.0, |across| Hsv { hue: across, saturation: 1.0, value: 1.0 }.color());
}

fn shade_all(painter: &mut Painter, falls: f32, color: impl Fn(f32) -> Color) {
    let radius = CORNER * painter.scale();
    let picture = painter.pixels();
    let (across, down) = (picture.width.max(1) as usize, picture.height.max(1) as usize);
    let columns: Vec<[f32; 3]> = (0..across)
        .map(|column| color((column as f32 + 0.5) / across as f32))
        .map(|shade| [shade.red, shade.green, shade.blue].map(|channel| channel * 255.0))
        .collect();
    let area = Rect::new(0.0, 0.0, across as f32, down as f32);
    let corner = radius.ceil() as usize;
    for (line, pixels) in picture.data.chunks_exact_mut(across * 4).enumerate() {
        let light = 1.0 - falls * (line as f32 + 0.5) / down as f32;
        for (pixel, [red, green, blue]) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            *pixel = [red * light + 0.5, green * light + 0.5, blue * light + 0.5, 255.0].map(|channel| channel as u8);
        }
        if line < corner || line + corner >= down {
            let ends = (0..corner.min(across)).chain(across.saturating_sub(corner)..across);
            for column in ends {
                let at = Point::new(column as f32 + 0.5, line as f32 + 0.5);
                let cover = coverage(rounded_rect_distance(at, &area, radius));
                pixels[column * 4 + 3] = (cover * 255.0).round() as u8;
            }
        }
    }
}

fn knob<M: Clone>(at: Point, fill: Color) -> Element<M> {
    let half = KNOB * 0.5;
    column()
        .absolute()
        .size(KNOB, KNOB)
        .margin(Insets { left: at.x - half, top: at.y - half, ..Insets::ZERO })
        .paint(Paint {
            background: Some(fill),
            border: Some(Border { width: 2.0, colors: Sides::all(Color::WHITE) }),
            radius: half,
            ..Paint::default()
        })
        .soft_shadow(Color::BLACK.with_alpha(0.6), Point::ZERO, 3)
}

fn holder<M: Clone>(theme: &Theme, size: Size) -> Element<M> {
    let theme = *theme;
    stack()
        .size(size.width, size.height)
        .paint(theme.ready(theme.radius))
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Crosshair)
        .focusable(true)
}

fn within(event: &PointerEvent) -> Option<(f32, f32)> {
    let across = (event.local.x / event.size.width.max(1.0)).clamp(0.0, 1.0);
    let down = (event.local.y / event.size.height.max(1.0)).clamp(0.0, 1.0);
    (event.phase != PointerPhase::Up).then_some((across, down))
}

fn same(first: Color, second: Color) -> bool {
    let apart = |one: f32, other: f32| (one - other).abs() > ALIKE;
    !(apart(first.red, second.red) || apart(first.green, second.green) || apart(first.blue, second.blue))
}

/// Begin with `ColorPickerProps::new`, and change what should be different.
pub struct ColorPickerProps<M> {
    /// Its key, and the start of the keys of what's in it.
    pub name: Arc<str>,
    pub value: Color,
    pub on_change: Callback<Color, M>,
}

impl<M> ColorPickerProps<M> {
    pub fn new(name: impl Into<Arc<str>>, value: Color, on_change: Callback<Color, M>) -> ColorPickerProps<M> {
        ColorPickerProps { name: name.into(), value, on_change }
    }
}

impl<M> Clone for ColorPickerProps<M> {
    fn clone(&self) -> ColorPickerProps<M> {
        ColorPickerProps { name: self.name.clone(), value: self.value, on_change: self.on_change.clone() }
    }
}

impl<M> PartialEq for ColorPickerProps<M> {
    fn eq(&self, other: &ColorPickerProps<M>) -> bool {
        self.name == other.name && self.value == other.value && self.on_change == other.on_change
    }
}

/// A square of shades, a strip of hues, and a field for the code of the colour. It has no transparency.
pub fn color_picker<M: Clone + Send + Sync + 'static>(props: ColorPickerProps<M>) -> Element<M> {
    component(render::<M>, props)
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &ColorPickerProps<M>) -> Element<M> {
    let ColorPickerProps { name, value, on_change } = props.clone();
    let theme = theme(cx);
    let said = words(cx);
    // Kept here as well as in `value`, since grey and black have no hue of their own to come back from.
    let shade = cx.state("shade", || Hsv::from(value));
    let typed = cx.state("typed", || None::<String>);
    let (blend, write) = (shade.setter(), typed.setter());
    let shade = if same(shade.get().color(), value) { *shade.get() } else { Hsv::from(value) };
    let change = move |to: Hsv| (blend.set(to), (write.set(None), on_change.call(to.color())));
    let (picked, nudged, slid, turned, wrote) =
        (change.clone(), change.clone(), change.clone(), change.clone(), change);
    let nudge = move |direction: Direction| {
        let (saturation, value) = match direction {
            Direction::Left => (shade.saturation - NUDGE, shade.value),
            Direction::Right => (shade.saturation + NUDGE, shade.value),
            Direction::Up => (shade.saturation, shade.value + NUDGE),
            Direction::Down => (shade.saturation, shade.value - NUDGE),
        };
        let to = Hsv { saturation: saturation.clamp(0.0, 1.0), value: value.clamp(0.0, 1.0), ..shade };
        (to != shade).then(|| nudged(to))
    };
    let square = holder(&theme, SQUARE)
        .key(format!("{name}-square"))
        .role(Role::Slider)
        .label(said.saturation_and_brightness.to_string())
        .value(shade.saturation)
        .on_pointer(move |event| {
            within(event).map(|(across, down)| picked(Hsv { saturation: across, value: 1.0 - down, ..shade }))
        })
        .on_nav(nudge)
        .child(painted(shade.hue, paint_square))
        .child(knob(Point::new(shade.saturation * SQUARE.width, (1.0 - shade.value) * SQUARE.height), shade.color()));
    let strip = holder(&theme, STRIP)
        .key(format!("{name}-hue"))
        .role(Role::Slider)
        .label(said.hue.to_string())
        .value(shade.hue)
        .on_pointer(move |event| within(event).map(|(across, _)| slid(Hsv { hue: across.min(0.9999), ..shade })))
        .on_nav(move |direction| {
            let hue = match direction {
                Direction::Left => (shade.hue - NUDGE * 0.5).max(0.0),
                Direction::Right => (shade.hue + NUDGE * 0.5).min(0.9999),
                _ => return None,
            };
            Some(turned(Hsv { hue, ..shade }))
        })
        .child(painted((), paint_strip))
        .child(knob(
            Point::new(shade.hue * STRIP.width, STRIP.height * 0.5),
            Hsv { hue: shade.hue, saturation: 1.0, value: 1.0 }.color(),
        ));
    let code = typed.get().clone().unwrap_or_else(|| hex(value));
    let entry = field(&theme, code)
        .key(format!("{name}-hex"))
        .label(said.color_code.to_string())
        .expand(1)
        .on_change(move |text| {
            let color = parse_hex(text).map(|color| wrote(Hsv::from(color)));
            (color, write.set(Some(text.to_owned())))
        })
        .on_focus(move |focused| (!focused).then(|| write.set(None)));
    let sample = Paint { background: Some(value), radius: theme.radius, ..theme.boxed(value, theme.line) };
    column().key(&*name).width(SQUARE.width).gap(10).child(square).child(strip).child(
        row()
            .gap(8)
            .align(Align::Center)
            .child(column().size(theme.control, theme.control).shrink(0).paint(sample))
            .child(entry),
    )
}
