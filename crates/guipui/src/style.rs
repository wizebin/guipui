//! Sizes and places: `Length`, `Align`, `Justify` and `Float`.

use crate::geometry::{Insets, Point, Rect, Size};

pub trait Number {
    fn to_f32(self) -> f32;
}

macro_rules! number {
    ($($kind:ty),*) => {
        $(impl Number for $kind {
            fn to_f32(self) -> f32 {
                self as f32
            }
        })*
    };
}

number!(f32, f64, i32, i64, u8, u16, u32, u64, usize);

impl<Amount: Number> From<Amount> for Insets {
    fn from(amount: Amount) -> Insets {
        Insets::all(amount.to_f32())
    }
}

impl<Across: Number, Down: Number> From<(Across, Down)> for Insets {
    fn from((across, down): (Across, Down)) -> Insets {
        Insets::symmetric(across.to_f32(), down.to_f32())
    }
}

/// How long a side is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    Px(f32),
    /// As large as what's in it.
    #[default]
    Fit,
    /// A share of the room that's left, against the others that fill.
    Fill(f32),
    /// A part of what it's in, where 1 is all.
    Parent(f32),
    /// A part of the window, where 1 is all.
    Screen(f32),
}

impl<N: Number> From<N> for Length {
    fn from(pixels: N) -> Length {
        Length::Px(pixels.to_f32())
    }
}

/// Where something goes across the line it's in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    #[default]
    Stretch,
}

/// Where things go along the line they're in, when there's room to spare.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Below,
    Above,
    Right,
    Left,
    Over,
    Screen,
    At(Point),
    /// Above this, or below it.
    Around(Rect),
}

/// Where something that floats goes. With no room there it goes to the other side, and it stays in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Float {
    pub anchor: Anchor,
    pub align: Align,
    pub gap: f32,
}

const FLOAT_MARGIN: f32 = 4.0;

impl Float {
    const fn new(anchor: Anchor) -> Float {
        Float { anchor, align: Align::Start, gap: 0.0 }
    }

    pub const fn below() -> Float {
        Float::new(Anchor::Below)
    }

    pub const fn above() -> Float {
        Float::new(Anchor::Above)
    }

    pub const fn right() -> Float {
        Float::new(Anchor::Right)
    }

    pub const fn left() -> Float {
        Float::new(Anchor::Left)
    }

    /// On top of its parent.
    pub const fn over() -> Float {
        Float::new(Anchor::Over)
    }

    /// Covers the window, also under a phone's clock with `Window::fills_edges`: what's in it is to stay clear of that.
    pub const fn screen() -> Float {
        Float::new(Anchor::Screen)
    }

    pub const fn at(point: Point) -> Float {
        Float::new(Anchor::At(point))
    }

    /// Above `rect`, or below it with no room there.
    pub const fn around(rect: Rect) -> Float {
        Float::new(Anchor::Around(rect))
    }

    pub const fn align(mut self, align: Align) -> Float {
        self.align = align;
        self
    }

    pub fn gap(mut self, gap: impl Number) -> Float {
        self.gap = gap.to_f32();
        self
    }

    pub fn place(&self, parent: &Rect, size: Size, surface: &Rect) -> Point {
        let lined_up = |start: f32, length: f32, own: f32| match self.align {
            Align::Start | Align::Stretch => start,
            Align::Center => start + (length - own) * 0.5,
            Align::End => start + length - own,
        };
        let beside = |before: f32, after: f32, own: f32, low: f32, high: f32, wants_after: bool| {
            let (fits_before, fits_after) = (before - own >= low, after + own <= high);
            if (wants_after && (fits_after || !fits_before)) || (!wants_after && !fits_before && fits_after) {
                after
            } else {
                before - own
            }
        };
        if self.anchor == Anchor::Screen {
            return Point::new(surface.x, surface.y);
        }
        let parent = if let Anchor::Around(rect) = &self.anchor { rect } else { parent };
        let (left, top) = (surface.x + FLOAT_MARGIN, surface.y + FLOAT_MARGIN);
        let (right, bottom) = (surface.right() - FLOAT_MARGIN, surface.bottom() - FLOAT_MARGIN);
        let across = lined_up(parent.x, parent.width, size.width);
        let down = lined_up(parent.y, parent.height, size.height);
        let (x, y) = match self.anchor {
            Anchor::Below | Anchor::Above | Anchor::Around(_) => {
                let after = self.anchor == Anchor::Below;
                (across, beside(parent.y - self.gap, parent.bottom() + self.gap, size.height, top, bottom, after))
            }
            Anchor::Right | Anchor::Left => {
                let after = self.anchor == Anchor::Right;
                (beside(parent.x - self.gap, parent.right() + self.gap, size.width, left, right, after), down)
            }
            Anchor::Over | Anchor::Screen => (across, down),
            Anchor::At(point) => (
                beside(point.x, point.x, size.width, left, right, true),
                beside(point.y, point.y, size.height, top, bottom, true),
            ),
        };
        Point::new(x.min(right - size.width).max(left), y.min(bottom - size.height).max(top))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub width: Length,
    pub height: Length,
    pub min_width: Option<Length>,
    pub max_width: Option<Length>,
    pub min_height: Option<Length>,
    pub max_height: Option<Length>,
    pub expand: f32,
    pub shrink: f32,
    pub padding: Insets,
    pub margin: Insets,
    pub gap: f32,
    pub justify: Justify,
    pub align: Align,
    pub align_x: Option<Align>,
    pub align_y: Option<Align>,
    pub absolute: bool,
    pub put_away: bool,
    pub aspect: Option<f32>,
    pub float: Option<Float>,
}

impl Style {
    pub(crate) fn over(&self, inner: &Style) -> Style {
        let usual = Style::default();
        Style {
            min_width: self.min_width.or(inner.min_width),
            max_width: self.max_width.or(inner.max_width),
            min_height: self.min_height.or(inner.min_height),
            max_height: self.max_height.or(inner.max_height),
            align_x: self.align_x.or(inner.align_x),
            align_y: self.align_y.or(inner.align_y),
            aspect: self.aspect.or(inner.aspect),
            float: self.float.or(inner.float),
            width: if self.width == usual.width { inner.width } else { self.width },
            height: if self.height == usual.height { inner.height } else { self.height },
            expand: if self.expand == usual.expand { inner.expand } else { self.expand },
            shrink: if self.shrink == usual.shrink { inner.shrink } else { self.shrink },
            padding: if self.padding == usual.padding { inner.padding } else { self.padding },
            margin: if self.margin == usual.margin { inner.margin } else { self.margin },
            gap: if self.gap == usual.gap { inner.gap } else { self.gap },
            justify: if self.justify == usual.justify { inner.justify } else { self.justify },
            align: if self.align == usual.align { inner.align } else { self.align },
            absolute: self.absolute || inner.absolute,
            put_away: self.put_away || inner.put_away,
        }
    }
}

impl Default for Style {
    fn default() -> Style {
        Style {
            width: Length::Fit,
            height: Length::Fit,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            expand: 0.0,
            shrink: 1.0,
            padding: Insets::ZERO,
            margin: Insets::ZERO,
            gap: 0.0,
            justify: Justify::Start,
            align: Align::Stretch,
            align_x: None,
            align_y: None,
            absolute: false,
            put_away: false,
            aspect: None,
            float: None,
        }
    }
}
