//! `Color`, `Paint` and `Transform`: how an element looks.

pub mod bent;
pub mod canvas;
pub mod display;
pub mod frost;
pub mod image;
pub mod layers;
pub mod panel;
pub mod picture;
pub mod projection;
pub mod raster;
pub mod shader;
pub mod stroke;

use crate::geometry::{Point, Rect};
use crate::paint::projection::{Projection, Turn};
use crate::style::Number;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

pub fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
}

pub fn linear_to_srgb(channel: f32) -> f32 {
    if channel <= 0.003_130_8 { channel * 12.92 } else { 1.055 * channel.powf(1.0 / 2.4) - 0.055 }
}

impl Color {
    pub const TRANSPARENT: Color = Color::srgba(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Color = Color::srgb(0.0, 0.0, 0.0);
    pub const WHITE: Color = Color::srgb(1.0, 1.0, 1.0);

    pub const fn srgb(red: f32, green: f32, blue: f32) -> Color {
        Color { red, green, blue, alpha: 1.0 }
    }

    pub const fn srgba(red: f32, green: f32, blue: f32, alpha: f32) -> Color {
        Color { red, green, blue, alpha }
    }

    /// As in `Color::hex(0x2f_6fed)`.
    pub const fn hex(value: u32) -> Color {
        Color::srgb(
            ((value >> 16) & 0xff) as f32 / 255.0,
            ((value >> 8) & 0xff) as f32 / 255.0,
            (value & 0xff) as f32 / 255.0,
        )
    }

    pub const fn with_alpha(self, alpha: f32) -> Color {
        Color { alpha, ..self }
    }

    /// From this at 0 to `other` at 1.
    pub fn mix(self, other: Color, amount: f32) -> Color {
        let lerp = |from: f32, to: f32| from + (to - from) * amount;
        Color::srgba(
            lerp(self.red, other.red),
            lerp(self.green, other.green),
            lerp(self.blue, other.blue),
            lerp(self.alpha, other.alpha),
        )
    }

    pub fn linear_premultiplied(self) -> [f32; 4] {
        [
            srgb_to_linear(self.red) * self.alpha,
            srgb_to_linear(self.green) * self.alpha,
            srgb_to_linear(self.blue) * self.alpha,
            self.alpha,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sides<T> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl<T: Copy> Sides<T> {
    pub const fn all(value: T) -> Sides<T> {
        Sides { top: value, right: value, bottom: value, left: value }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub width: f32,
    pub colors: Sides<Color>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub color: Color,
    pub offset: Point,
    pub blur: f32,
}

impl Shadow {
    pub const fn hard(color: Color, offset: Point) -> Shadow {
        Shadow { color, offset, blur: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl Corners {
    pub const ZERO: Corners = Corners::all(0.0);

    pub const fn all(radius: f32) -> Corners {
        Corners { top_left: radius, top_right: radius, bottom_right: radius, bottom_left: radius }
    }

    pub const fn top(radius: f32) -> Corners {
        Corners { top_left: radius, top_right: radius, bottom_right: 0.0, bottom_left: 0.0 }
    }

    pub const fn bottom(radius: f32) -> Corners {
        Corners { top_left: 0.0, top_right: 0.0, bottom_right: radius, bottom_left: radius }
    }

    pub fn array(&self) -> [f32; 4] {
        [self.top_left, self.top_right, self.bottom_right, self.bottom_left]
    }

    pub fn scaled(&self, by: f32) -> Corners {
        let [top_left, top_right, bottom_right, bottom_left] = self.array().map(|radius| radius * by);
        Corners { top_left, top_right, bottom_right, bottom_left }
    }

    fn toward(&self, other: &Corners, amount: f32) -> Corners {
        Corners {
            top_left: blend(self.top_left, other.top_left, amount),
            top_right: blend(self.top_right, other.top_right, amount),
            bottom_right: blend(self.bottom_right, other.bottom_right, amount),
            bottom_left: blend(self.bottom_left, other.bottom_left, amount),
        }
    }
}

impl From<f32> for Corners {
    fn from(radius: f32) -> Corners {
        Corners::all(radius)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub from: Color,
    pub to: Color,
    /// In radians: 0 runs left to right, a quarter turn top to bottom.
    pub angle: f32,
}

impl Gradient {
    pub fn along(angle: f32, x: f32, y: f32, width: f32, height: f32) -> f32 {
        let (sin, cos) = angle.sin_cos();
        let reach = (cos.abs() * width + sin.abs() * height) * 0.5;
        ((x * cos + y * sin) / (2.0 * reach.max(1e-6)) + 0.5).clamp(0.0, 1.0)
    }
}

/// A line around something, drawn over what's in it and what's beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub width: f32,
    /// From the edges out to the line.
    pub gap: f32,
    pub color: Color,
}

/// How a box looks. Each part that's None is left as it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub background: Option<Color>,
    pub gradient: Option<Gradient>,
    pub corners: Option<Corners>,
    pub radius: f32,
    pub border: Option<Border>,
    /// None is that of what's around it.
    pub color: Option<Color>,
    pub selection: Option<Color>,
    pub shadow: Option<Shadow>,
    pub box_shadow: Option<Shadow>,
    pub outline: Option<Outline>,
    /// How solid it is with everything in it, taken as one thing.
    pub opacity: f32,
    pub blend: Blend,
    /// How far what's behind it is blurred, in logical pixels, as `blur()` in CSS counts them.
    pub backdrop_blur: f32,
    pub desktop_blur: Option<BlurMaterial>,
}

/// What the system blurs the desktop with, which it makes light or dark as the user prefers but for `Dark`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BlurMaterial {
    /// As its menus have it.
    #[default]
    Menu,
    Popover,
    Sidebar,
    /// Dark whatever the user prefers.
    Dark,
}

/// How something is put over what's under it. All but the first need something solid there, and to be drawn by wgpu or on
/// the CPU. It happens in linear light, so it comes out a little different from the same in a browser.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Blend {
    #[default]
    Normal,
    /// Only ever darkens.
    Multiply,
    /// Only ever lightens.
    Screen,
    /// Adds light, as a glow does.
    Add,
    /// Cuts away what's behind it.
    Erase,
}

impl Paint {
    pub(crate) fn over(self, inner: &Paint) -> Paint {
        Look::new(Paint::default(), |_| self).over(inner)
    }
}

impl Default for Paint {
    fn default() -> Paint {
        Paint {
            background: None,
            gradient: None,
            corners: None,
            radius: 0.0,
            border: None,
            color: None,
            selection: None,
            shadow: None,
            box_shadow: None,
            outline: None,
            opacity: 1.0,
            blend: Blend::Normal,
            backdrop_blur: 0.0,
            desktop_blur: None,
        }
    }
}

fn blend(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

impl Shadow {
    fn toward(self, other: Shadow, amount: f32) -> Shadow {
        let offset =
            Point::new(blend(self.offset.x, other.offset.x, amount), blend(self.offset.y, other.offset.y, amount));
        Shadow { color: self.color.mix(other.color, amount), offset, blur: blend(self.blur, other.blur, amount) }
    }
}

fn between<T: Copy>(from: Option<T>, to: Option<T>, clear: impl Fn(T) -> T, toward: impl Fn(T, T) -> T) -> Option<T> {
    match (from, to) {
        (Some(from), Some(to)) => Some(toward(from, to)),
        (Some(from), None) => Some(toward(from, clear(from))),
        (None, Some(to)) => Some(toward(clear(to), to)),
        (None, None) => None,
    }
}

/// For changing a few things of a look, as in `.hovered(|paint| paint.background(lit).border(1.0, edge))`.
impl Paint {
    pub fn background(self, color: Color) -> Paint {
        Paint { background: Some(color), ..self }
    }

    pub fn color(self, color: Color) -> Paint {
        Paint { color: Some(color), ..self }
    }

    pub fn radius(self, radius: impl Number) -> Paint {
        Paint { radius: radius.to_f32(), ..self }
    }

    pub fn border(self, width: impl Number, color: Color) -> Paint {
        Paint { border: Some(Border { width: width.to_f32(), colors: Sides::all(color) }), ..self }
    }

    pub fn opacity(self, opacity: impl Number) -> Paint {
        Paint { opacity: opacity.to_f32(), ..self }
    }

    pub fn box_shadow(self, shadow: Shadow) -> Paint {
        Paint { box_shadow: Some(shadow), ..self }
    }

    /// See `Element::outline`.
    pub fn outline(self, width: impl Number, color: Color) -> Paint {
        let gap = self.outline.map_or(0.0, |outline| outline.gap);
        Paint { outline: Some(Outline { width: width.to_f32(), gap, color }), ..self }
    }

    pub fn selection(self, color: Color) -> Paint {
        Paint { selection: Some(color), ..self }
    }

    pub fn rounding(&self) -> Corners {
        self.corners.unwrap_or(Corners::all(self.radius))
    }

    /// Part of the way to `other`, from 0 to 1.
    pub fn toward(&self, other: &Paint, amount: f32) -> Paint {
        if amount >= 1.0 {
            return *other;
        }
        let fade = |color: Color| color.with_alpha(0.0);
        let border = between(
            self.border,
            other.border,
            |border| Border { width: 0.0, colors: border.colors },
            |from, to| {
                let side = |from: Color, to: Color| from.mix(to, amount);
                let colors = Sides {
                    top: side(from.colors.top, to.colors.top),
                    right: side(from.colors.right, to.colors.right),
                    bottom: side(from.colors.bottom, to.colors.bottom),
                    left: side(from.colors.left, to.colors.left),
                };
                Border { width: blend(from.width, to.width, amount), colors }
            },
        );
        let clear = |shadow: Shadow| Shadow { color: fade(shadow.color), ..shadow };
        Paint {
            background: between(self.background, other.background, fade, |from, to| from.mix(to, amount)),
            gradient: match (self.gradient, other.gradient) {
                (Some(from), Some(to)) => Some(Gradient {
                    from: from.from.mix(to.from, amount),
                    to: from.to.mix(to.to, amount),
                    angle: blend(from.angle, to.angle, amount),
                }),
                _ => other.gradient,
            },
            corners: (self.corners.is_some() || other.corners.is_some())
                .then(|| self.rounding().toward(&other.rounding(), amount)),
            radius: blend(self.radius, other.radius, amount),
            border,
            color: other.color.map(|to| self.color.map_or(to, |from| from.mix(to, amount))),
            selection: other.selection,
            shadow: between(self.shadow, other.shadow, clear, |from, to| from.toward(to, amount)),
            box_shadow: between(self.box_shadow, other.box_shadow, clear, |from, to| from.toward(to, amount)),
            outline: between(
                self.outline,
                other.outline,
                |outline| Outline { color: fade(outline.color), ..outline },
                |from, to| Outline {
                    width: blend(from.width, to.width, amount),
                    gap: blend(from.gap, to.gap, amount),
                    color: from.color.mix(to.color, amount),
                },
            ),
            opacity: blend(self.opacity, other.opacity, amount),
            blend: other.blend,
            backdrop_blur: blend(self.backdrop_blur, other.backdrop_blur, amount),
            desktop_blur: other.desktop_blur,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatePaint {
    pub focused: Option<Look>,
    pub hovered: Option<Look>,
    pub pressed: Option<Look>,
    pub disabled: Option<Look>,
}

impl StatePaint {
    pub(crate) fn over(&self, inner: &StatePaint) -> StatePaint {
        StatePaint {
            focused: self.focused.or(inner.focused),
            hovered: self.hovered.or(inner.hovered),
            pressed: self.pressed.or(inner.pressed),
            disabled: self.disabled.or(inner.disabled),
        }
    }
}

/// What a look changes, kept apart from the rest so that how an element is styled afterwards still counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    from: Paint,
    to: Paint,
}

impl Look {
    pub(crate) fn new(from: Paint, change: impl FnOnce(Paint) -> Paint) -> Look {
        Look { from, to: change(from) }
    }

    pub fn over(&self, paint: &Paint) -> Paint {
        fn pick<Part: PartialEq + Copy>(from: Part, to: Part, now: Part) -> Part {
            if from == to { now } else { to }
        }
        let Look { from, to } = self;
        Paint {
            background: pick(from.background, to.background, paint.background),
            gradient: pick(from.gradient, to.gradient, paint.gradient),
            corners: pick(from.corners, to.corners, paint.corners),
            radius: pick(from.radius, to.radius, paint.radius),
            border: pick(from.border, to.border, paint.border),
            color: pick(from.color, to.color, paint.color),
            selection: pick(from.selection, to.selection, paint.selection),
            shadow: pick(from.shadow, to.shadow, paint.shadow),
            box_shadow: pick(from.box_shadow, to.box_shadow, paint.box_shadow),
            outline: pick(from.outline, to.outline, paint.outline),
            opacity: pick(from.opacity, to.opacity, paint.opacity),
            blend: pick(from.blend, to.blend, paint.blend),
            backdrop_blur: pick(from.backdrop_blur, to.backdrop_blur, paint.backdrop_blur),
            desktop_blur: pick(from.desktop_blur, to.desktop_blur, paint.desktop_blur),
        }
    }
}

/// Moves, sizes and turns an element with everything in it, once it's been laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// How far it moves, in logical pixels.
    pub translate: Point,
    /// How many times larger it is each way. 1 is no change.
    pub scale: Point,
    /// Clockwise, in radians.
    pub rotate: f32,
    /// What stays put as it's sized and turned, as a part of its own size: 0 is its left or top, 1 its right or bottom, and
    /// 0.5 its middle, as it is unless set.
    pub origin: Point,
    pub opacity: f32,
    /// In space, towards or away from the viewer.
    pub turn: Turn,
    /// Towards the viewer from its own face, before it's turned, in logical pixels.
    pub lift: f32,
    /// How far away the viewer is, in logical pixels. The nearer, the more its near edge grows. 0 is no perspective.
    pub distance: f32,
    /// Isn't there once it faces away.
    pub one_sided: bool,
}

const DISTANCE: f32 = 900.0;

impl Default for Transform {
    fn default() -> Transform {
        Transform::NONE
    }
}

impl Transform {
    /// As it was laid out. Begin with this, and change what should be different.
    pub const NONE: Transform = Transform {
        translate: Point::ZERO,
        scale: Point::new(1.0, 1.0),
        rotate: 0.0,
        origin: Point::new(0.5, 0.5),
        opacity: 1.0,
        turn: Turn::NONE,
        lift: 0.0,
        distance: DISTANCE,
        one_sided: false,
    };

    /// By so much, in logical pixels.
    pub fn moved(self, by: impl Into<Point>) -> Transform {
        Transform { translate: self.translate + by.into(), ..self }
    }

    /// So many times larger, or smaller below 1.
    pub fn scaled(self, times: impl Number) -> Transform {
        Transform { scale: self.scale * times.to_f32(), ..self }
    }

    /// Clockwise, in radians.
    pub fn turned(self, by: impl Number) -> Transform {
        Transform { rotate: self.rotate + by.to_f32(), ..self }
    }

    /// From 0, where it can't be seen, to 1. A spring that goes past either end does no harm.
    pub fn faded(self, opacity: impl Number) -> Transform {
        Transform { opacity: self.opacity * opacity.to_f32().clamp(0.0, 1.0), ..self }
    }

    pub fn settled(self) -> Pose {
        Pose { transform: self, settled: true }
    }

    pub fn faces_viewer(&self) -> bool {
        let toward = self.turn.apply([0.0, 0.0, 1.0])[2];
        if self.distance > 0.0 { toward * self.distance > self.lift } else { toward > 0.0 }
    }

    pub fn projection(&self, rect: &Rect) -> Projection {
        if self.one_sided && !self.faces_viewer() {
            return Projection::NOWHERE;
        }
        let pivot = Point::new(rect.x + rect.width * self.origin.x, rect.y + rect.height * self.origin.y);
        let scaled = Projection::translate(Point::new(-pivot.x, -pivot.y)).then(Projection::scale(self.scale));
        let turned = match self.turn == Turn::NONE && self.lift == 0.0 {
            true => scaled,
            false => scaled.then(Projection::turn(self.turn, self.lift, self.distance)),
        };
        turned.then(Projection::rotate(self.rotate)).then(Projection::translate(pivot + self.translate))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub transform: Transform,
    pub settled: bool,
}

impl From<Transform> for Pose {
    fn from(transform: Transform) -> Pose {
        Pose { transform, settled: false }
    }
}
