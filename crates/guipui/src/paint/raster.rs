//! The reference renderer: GPU backends must match it.

use std::ops::Range;
use std::sync::OnceLock;

use crate::element::TextContent;
use crate::geometry::{Point, Rect, Size};
use crate::paint::canvas::Canvas;
use crate::paint::display::{DrawCommand, Layered};
use crate::paint::frost::Frost;
use crate::paint::image::{ImageId, ImageSource, Pixmap, Textures, snap};
use crate::paint::projection::Projection;
use crate::paint::stroke::{self, Stroke};
use crate::paint::{Blend, Border, Color, Corners, Gradient, linear_to_srgb, srgb_to_linear};
use crate::text::fonts::Fonts;

pub const ATLAS_MARGIN: f32 = 1.0;

pub fn rounded_rect_distance(point: Point, rect: &Rect, radius: f32) -> f32 {
    let half_width = rect.width * 0.5;
    let half_height = rect.height * 0.5;
    let radius = radius.min(half_width).min(half_height).max(0.0);
    let center = rect.center();
    let reach_x = (point.x - center.x).abs() - half_width + radius;
    let reach_y = (point.y - center.y).abs() - half_height + radius;
    let outside = Point::new(reach_x.max(0.0), reach_y.max(0.0)).length();
    outside + reach_x.max(reach_y).min(0.0) - radius
}

pub fn corner_distance(point: Point, rect: &Rect, corners: &Corners) -> f32 {
    let center = rect.center();
    let radius = match (point.x < center.x, point.y < center.y) {
        (true, true) => corners.top_left,
        (false, true) => corners.top_right,
        (false, false) => corners.bottom_right,
        (true, false) => corners.bottom_left,
    };
    rounded_rect_distance(point, rect, radius)
}

/// Grown by a physical pixel for the antialiased edge. GPU quads must cover exactly this.
pub fn shape_area(local: &Rect, stretch: f32) -> Rect {
    let grow = 1.0 / stretch.max(1e-3);
    Rect::new(local.x - grow, local.y - grow, local.width + grow * 2.0, local.height + grow * 2.0)
}

pub fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

pub fn shadow_coverage(distance: f32, blur: f32) -> f32 {
    let through = (0.5 - distance / (2.0 * blur.max(0.5))).clamp(0.0, 1.0);
    through * through * (3.0 - 2.0 * through)
}

pub fn shadow_area(local: &Rect, blur: f32, stretch: f32) -> Rect {
    let grow = blur + 1.0 / stretch.max(1e-3);
    Rect::new(local.x - grow, local.y - grow, local.width + grow * 2.0, local.height + grow * 2.0)
}

pub fn border_side(point: Point, rect: &Rect) -> usize {
    let distances = [point.y - rect.y, rect.right() - point.x, rect.bottom() - point.y, point.x - rect.x];
    let mut nearest = 0;
    for side in 1..4 {
        if distances[side] < distances[nearest] {
            nearest = side;
        }
    }
    nearest
}

pub(crate) fn decode_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|value| srgb_to_linear(value as f32 / 255.0)))
}

fn encode_exactly(channel: f32) -> u8 {
    (linear_to_srgb(channel.clamp(0.0, 1.0)) * 255.0).round() as u8
}

const ENCODE_BUCKETS: usize = 4096;

struct Encoding {
    foot: [u8; ENCODE_BUCKETS + 1],
    least: [f32; 256],
}

fn encoding() -> &'static Encoding {
    static TABLE: OnceLock<Encoding> = OnceLock::new();
    TABLE.get_or_init(|| {
        let foot = std::array::from_fn(|bucket| encode_exactly(bucket as f32 / ENCODE_BUCKETS as f32));
        // Floats from 0 to 1 sort as their bits do, so this halves the bits.
        let least = std::array::from_fn(|value| {
            let (mut below, mut reaching) = (0u32, 1.0f32.to_bits());
            if value == 0 {
                return 0.0;
            }
            while reaching - below > 1 {
                let middle = below + (reaching - below) / 2;
                if usize::from(encode_exactly(f32::from_bits(middle))) >= value {
                    reaching = middle;
                } else {
                    below = middle;
                }
            }
            f32::from_bits(reaching)
        });
        Encoding { foot, least }
    })
}

pub(crate) fn encode(channel: f32) -> u8 {
    let table = encoding();
    let channel = channel.clamp(0.0, 1.0);
    let mut value = table.foot[(channel * ENCODE_BUCKETS as f32) as usize];
    while value < 255 && channel >= table.least[usize::from(value) + 1] {
        value += 1;
    }
    value
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PixelRect {
    pub fn whole(picture: &Pixmap) -> PixelRect {
        PixelRect { left: 0, top: 0, right: picture.width as i32, bottom: picture.height as i32 }
    }

    pub fn area(&self) -> u64 {
        if self.is_empty() { 0 } else { (self.right - self.left) as u64 * (self.bottom - self.top) as u64 }
    }

    pub fn rect(&self) -> Rect {
        let (width, height) = ((self.right - self.left).max(0), (self.bottom - self.top).max(0));
        Rect::new(self.left as f32, self.top as f32, width as f32, height as f32)
    }

    pub fn from_rect(rect: &Rect, scale: f32) -> PixelRect {
        PixelRect {
            left: (rect.x * scale).round() as i32,
            top: (rect.y * scale).round() as i32,
            right: (rect.right() * scale).round() as i32,
            bottom: (rect.bottom() * scale).round() as i32,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// Nothing wide or tall where they don't meet, and never less than that.
    pub fn intersect(&self, other: &PixelRect) -> PixelRect {
        let (left, top) = (self.left.max(other.left), self.top.max(other.top));
        let (right, bottom) = (self.right.min(other.right), self.bottom.min(other.bottom));
        PixelRect { left, top, right: right.max(left), bottom: bottom.max(top) }
    }

    /// What has both in it. An empty one is nowhere.
    pub fn union(&self, other: &PixelRect) -> PixelRect {
        match (self.is_empty(), other.is_empty()) {
            (true, _) => *other,
            (_, true) => *self,
            _ => PixelRect {
                left: self.left.min(other.left),
                top: self.top.min(other.top),
                right: self.right.max(other.right),
                bottom: self.bottom.max(other.bottom),
            },
        }
    }
}

pub fn physical(rect: &Rect, scale: f32) -> Rect {
    Rect::new(rect.x * scale, rect.y * scale, rect.width * scale, rect.height * scale)
}

pub fn physical_transform(transform: Projection, scale: f32) -> Projection {
    if transform.is_identity() {
        return Projection::IDENTITY;
    }
    let down = Projection::scale(Point::new(1.0 / scale, 1.0 / scale));
    let up = Projection::scale(Point::new(scale, scale));
    down.then(transform).then(up)
}

#[derive(Clone, Copy, Debug)]
pub struct Placing {
    pub clip: PixelRect,
    pub within: Option<Rect>,
    pub transform: Projection,
    pub opacity: f32,
    /// Whether it has been where it is for a while, so that what's in it is worth drawing for just there.
    pub still: bool,
}

/// The largest side of a picture that's only so large because it's zoomed into.
const LARGEST_DETAIL: f32 = 4096.0;
const LARGEST_LETTER: f32 = 400.0;

fn no_larger(detail: f32, size: f32, most: f32) -> f32 {
    detail.min((most / size.max(1.0)).max(1.0))
}

/// How the letters of a text are drawn before they're put where they show.
pub struct Lettering {
    /// How many times larger than on something flat.
    pub detail: f32,
    /// Where the corner of what they're in comes out, for letters drawn for whole pixels of the surface.
    shift: Point,
    scale: f32,
}

impl Lettering {
    pub fn new(placing: &Placing, rect: &Rect, content: &TextContent, scale: f32) -> Lettering {
        let Placing { transform, still, .. } = placing;
        let exact = transform.upright().filter(|_| *still && !transform.is_identity());
        if let Some((detail, shift)) = exact.filter(|(detail, _)| content.size * scale * detail <= LARGEST_LETTER) {
            return Lettering { detail, shift, scale };
        }
        let detail = no_larger(transform.detail(&physical(rect, scale)), content.size * scale, LARGEST_LETTER);
        Lettering { detail, shift: Point::ZERO, scale }
    }

    fn away(&self) -> Point {
        self.shift * (1.0 / (self.scale * self.detail))
    }

    /// Where to have the text placed, at `scale` times `detail`.
    pub fn origin(&self, rect: &Rect) -> Point {
        Point::new(rect.x, rect.y) + self.away()
    }

    /// Where a line or a mark beside the letters goes.
    pub fn beside(&self, rect: &Rect) -> Rect {
        let away = self.away();
        Rect { x: rect.x - away.x, y: rect.y - away.y, ..*rect }
    }

    pub fn letter(&self, x: i32, y: i32, width: u32, height: u32) -> Rect {
        let (x, y) = (x as f32 - self.shift.x, y as f32 - self.shift.y);
        let along = 1.0 / self.detail;
        Rect::new(x * along, y * along, width as f32 * along, height as f32 * along)
    }
}

pub fn picture_detail(placing: &Placing, rect: &Rect, (width, height): (u32, u32), scale: f32) -> f32 {
    let exact = placing.transform.upright().filter(|_| placing.still);
    let detail = exact.map_or_else(|| placing.transform.detail(&physical(rect, scale)), |(detail, _)| detail);
    no_larger(detail, width.max(height) as f32, LARGEST_DETAIL)
}

pub fn at_detail(side: u32, detail: f32) -> u32 {
    ((side as f32 * detail).round() as u32).max(1)
}

impl Placing {
    pub fn on(clip: PixelRect) -> Placing {
        Placing { clip, within: None, transform: Projection::IDENTITY, opacity: 1.0, still: true }
    }

    pub fn clipped(self, to: &Rect, scale: f32) -> Placing {
        let to = PixelRect::from_rect(to, scale);
        if self.transform.is_identity() {
            return Placing { clip: self.clip.intersect(&to), ..self };
        }
        let to = to.rect();
        Placing { within: Some(self.within.map_or(to, |within| within.intersect(&to))), ..self }
    }

    pub fn transformed(self, by: Projection, opacity: f32, still: bool, scale: f32) -> Placing {
        // Nothing is left of an empty one, though what's around it once it's turned isn't empty.
        let bounds = |within: Rect| if within.is_empty() { Some(within) } else { self.transform.bounds(&within) };
        let shown = self.within.and_then(bounds);
        let clip = shown.map_or(self.clip, |shown| self.clip.intersect(&PixelRect::from_rect(&shown, 1.0)));
        let transform = physical_transform(by, scale).then(self.transform);
        Placing { clip, within: None, transform, opacity: self.opacity * opacity, still: self.still && still }
    }

    /// The pixels something may show on.
    pub fn reached(&self, area: &Rect, scale: f32) -> PixelRect {
        let area = physical(area, scale);
        let area = shape_area(&area, self.transform.least_stretch(&area));
        let Some(shown) = self.transform.bounds(&self.cut(area)) else { return self.clip };
        PixelRect {
            left: shown.x.floor() as i32,
            top: shown.y.floor() as i32,
            right: shown.right().ceil() as i32,
            bottom: shown.bottom().ceil() as i32,
        }
        .intersect(&self.clip)
    }

    pub fn cut(&self, area: Rect) -> Rect {
        self.within.map_or(area, |within| area.intersect(&within))
    }
}

#[derive(Clone, Copy)]
enum Fill {
    Solid(Color),
    Gradient(Gradient),
}

fn seen_at(inverse: &Projection, x: i32, y: i32) -> Option<Point> {
    inverse.apply(Point::new(x as f32 + 0.5, y as f32 + 0.5))
}

/// How many pixels there are to each unit of a distance, across the edge it's from. Measured between the same pixels as
/// a GPU does, which works in blocks of four.
fn stretch_across(inverse: &Projection, x: i32, y: i32, point: Point, distance: impl Fn(Point) -> f32) -> f32 {
    let step = |from: (i32, i32), to: (i32, i32)| {
        let (from, to) = (seen_at(inverse, from.0, from.1)?, seen_at(inverse, to.0, to.1)?);
        Some(distance(point + to - from) - distance(point))
    };
    let (left, top) = (x & !1, y & !1);
    let across = step((left, y), (left + 1, y)).unwrap_or(1.0);
    let down = step((x, top), (x, top + 1)).unwrap_or(1.0);
    1.0 / across.hypot(down).max(LEAST_STEP)
}

const LEAST_STEP: f32 = 1e-4;

/// Where a level line goes into a shape with four corners, and out of it. Two that share an edge agree on it exactly.
fn crossed(corners: &[Point; 4], y: f32) -> Option<(f32, f32)> {
    let mut span = None::<(f32, f32)>;
    for place in 0..4 {
        let (one, other) = (corners[place], corners[(place + 1) % 4]);
        let (upper, lower) = if (one.y, one.x) <= (other.y, other.x) { (one, other) } else { (other, one) };
        if upper.y <= y && y < lower.y {
            let x = upper.x + (lower.x - upper.x) * ((y - upper.y) / (lower.y - upper.y));
            span = Some(span.map_or((x, x), |(first, last)| (first.min(x), last.max(x))));
        }
    }
    span
}

struct Opened {
    under: Pixmap,
    origin: (i32, i32),
    area: PixelRect,
    layered: Layered,
}

struct Target<'a> {
    pixmap: &'a mut Pixmap,
    /// Which pixel is the first of `pixmap`.
    origin: (i32, i32),
    opened: Vec<Opened>,
    scale: f32,
    placings: Vec<Placing>,
    fonts: &'a Fonts,
    textures: &'a Textures,
}

pub fn rasterize(commands: &[DrawCommand], size: Size, scale: f32, fonts: &Fonts, textures: &Textures) -> Pixmap {
    let width = (size.width * scale).round() as u32;
    let height = (size.height * scale).round() as u32;
    let mut pixmap = Pixmap::new(width, height);
    rasterize_over(commands, &mut pixmap, scale, fonts, textures);
    pixmap
}

pub fn rasterize_over(commands: &[DrawCommand], pixmap: &mut Pixmap, scale: f32, fonts: &Fonts, textures: &Textures) {
    let full = PixelRect { left: 0, top: 0, right: pixmap.width as i32, bottom: pixmap.height as i32 };
    let mut canvas = Target {
        pixmap,
        origin: (0, 0),
        opened: Vec::new(),
        scale,
        placings: vec![Placing::on(full)],
        fonts,
        textures,
    };
    for command in commands {
        canvas.draw(command);
    }
    while !canvas.opened.is_empty() {
        canvas.close();
    }
}

const MIDDLE_SLACK: f32 = 0.01;

struct Middle {
    center: Point,
    half: Size,
    edge: f32,
    corner: f32,
    shared: Option<f32>,
}

impl Middle {
    fn new(local: &Rect, corners: &Corners, border_width: f32) -> Middle {
        let half = Size::new(local.width * 0.5, local.height * 0.5);
        let widest = corners.top_left.max(corners.top_right).max(corners.bottom_right).max(corners.bottom_left);
        let edge = border_width.max(0.0) + 0.5 + MIDDLE_SLACK;
        let corner = widest.min(half.width).min(half.height).max(0.0) + MIDDLE_SLACK;
        let radii = corners.array().map(|radius| radius.min(half.width).min(half.height).max(0.0));
        let shared = radii.iter().all(|radius| *radius == radii[0]).then_some(radii[0]);
        Middle { center: local.center(), half, edge, corner: corner.max(edge), shared }
    }

    fn level(&self, y: i32, left: i32, right: i32) -> (i32, i32) {
        let Some(radius) = self.shared else { return (right, right) };
        let depth = self.half.height - (y as f32 + 0.5 - self.center.y).abs();
        let reach = self.half.width - radius.max(depth) - MIDDLE_SLACK;
        let first = ((self.center.x - reach - 0.5).ceil() as i32).clamp(left, right);
        let last = ((self.center.x + reach - 0.5).floor() as i32 + 1).clamp(first, right);
        (first, last)
    }

    fn span(&self, y: i32, left: i32, right: i32) -> (i32, i32) {
        let down = (y as f32 + 0.5 - self.center.y).abs();
        if down > self.half.height - self.edge {
            return (right, right);
        }
        let inset = if down > self.half.height - self.corner { self.corner } else { self.edge };
        let reach = self.half.width - inset;
        let first = ((self.center.x - reach - 0.5).ceil() as i32).clamp(left, right);
        let last = ((self.center.x + reach - 0.5).floor() as i32 + 1).clamp(first, right);
        (first, last)
    }
}

type Texel<'a> = dyn Fn(i32, i32) -> [f32; 4] + 'a;

fn bilinear(texel: &Texel, texel_x: f32, texel_y: f32) -> [f32; 4] {
    let (left, top) = (texel_x.floor(), texel_y.floor());
    let (across, down) = (texel_x - left, texel_y - top);
    let (column, row) = (left as i32, top as i32);
    let corners = [
        (texel(column, row), (1.0 - across) * (1.0 - down)),
        (texel(column + 1, row), across * (1.0 - down)),
        (texel(column, row + 1), (1.0 - across) * down),
        (texel(column + 1, row + 1), across * down),
    ];
    let mut sum = [0.0; 4];
    for (value, weight) in corners {
        for channel in 0..4 {
            sum[channel] += value[channel] * weight;
        }
    }
    sum
}

fn premultiplied(pixels: &Pixmap, table: &[f32; 256], column: i32, row: i32) -> [f32; 4] {
    let [red, green, blue, alpha] = pixels.pixel(column as u32, row as u32);
    [table[red as usize], table[green as usize], table[blue as usize], f32::from(alpha) / 255.0]
}

fn encoded([red, green, blue, alpha]: [f32; 4]) -> [u8; 4] {
    [encode(red), encode(green), encode(blue), (alpha * 255.0).round().clamp(0.0, 255.0) as u8]
}

fn blurred(source: &Pixmap, frost: &Frost) -> Pixmap {
    let table = decode_table();
    let made = |sum: &dyn Fn(i32, i32) -> [f32; 4]| {
        let mut made = Pixmap::new(frost.width, frost.height);
        for (place, pixel) in made.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *pixel = encoded(sum((place as u32 % frost.width) as i32, (place as u32 / frost.width) as i32));
        }
        made
    };
    let add = |sum: &mut [f32; 4], more: [f32; 4], weight: f32| {
        sum.iter_mut().zip(more).for_each(|(sum, more)| *sum += more * weight);
    };
    let [left, top] = frost.from;
    let [width, height] = frost.surface;
    let shrunk = made(&|column, row| {
        let mut sum = [0.0; 4];
        for down in 0..frost.step {
            for across in 0..frost.step {
                let x = (left + column * frost.step + across).clamp(0, width - 1);
                let y = (top + row * frost.step + down).clamp(0, height - 1);
                add(&mut sum, premultiplied(source, table, x, y), 1.0);
            }
        }
        sum.map(|channel| channel / (frost.step * frost.step) as f32)
    });
    let weights: Vec<f32> =
        (-frost.reach..=frost.reach).map(|away| (-0.5 * (away as f32 / frost.spread).powi(2)).exp()).collect();
    let total: f32 = weights.iter().sum();
    let spread = |from: &Pixmap, along: (i32, i32)| {
        made(&|column, row| {
            let mut sum = [0.0; 4];
            for (away, weight) in (-frost.reach..).zip(&weights) {
                let x = (column + along.0 * away).clamp(0, frost.width as i32 - 1);
                let y = (row + along.1 * away).clamp(0, frost.height as i32 - 1);
                add(&mut sum, premultiplied(from, table, x, y), *weight);
            }
            sum.map(|channel| channel / total)
        })
    };
    spread(&spread(&shrunk, (1, 0)), (0, 1))
}

impl Target<'_> {
    fn placing(&self) -> Placing {
        *self.placings.last().expect("the surface's own is never popped")
    }

    fn transform(&self) -> (Projection, f32) {
        let placing = self.placing();
        (placing.transform, placing.opacity)
    }

    fn blend(&mut self, x: i32, y: i32, source: [f32; 4]) {
        if source == [0.0; 4] {
            return;
        }
        let table = decode_table();
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        let at = ((y as u32 * self.pixmap.width + x as u32) * 4) as usize;
        let destination = &mut self.pixmap.data[at..at + 4];
        if source[3] == 1.0 {
            destination.copy_from_slice(&[encode(source[0]), encode(source[1]), encode(source[2]), 255]);
            return;
        }
        let keep = 1.0 - source[3];
        for channel in 0..3 {
            destination[channel] = encode(source[channel] + table[destination[channel] as usize] * keep);
        }
        let alpha = source[3] + (destination[3] as f32 / 255.0) * keep;
        destination[3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    fn put(&mut self, x: i32, y: i32, pixel: [u8; 4]) {
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        let at = ((y as u32 * self.pixmap.width + x as u32) * 4) as usize;
        self.pixmap.data[at..at + 4].copy_from_slice(&pixel);
    }

    fn fill(&mut self, y: i32, first: i32, last: i32, source: [f32; 4]) {
        if first >= last || source == [0.0; 4] {
            return;
        }
        if source[3] < 1.0 {
            for x in first..last {
                self.blend(x, y, source);
            }
            return;
        }
        let (y, first, last) = (y - self.origin.1, first - self.origin.0, last - self.origin.0);
        let solid = [encode(source[0]), encode(source[1]), encode(source[2]), 255];
        let row = (y as u32 * self.pixmap.width) as usize;
        let run = &mut self.pixmap.data[(row + first as usize) * 4..(row + last as usize) * 4];
        run.as_chunks_mut::<4>().0.fill(solid);
    }

    fn open(&mut self, layered: &Layered) {
        let area = self.placing().reached(&layered.area, self.scale);
        let (width, height) = ((area.right - area.left).max(1) as u32, (area.bottom - area.top).max(1) as u32);
        let under = std::mem::replace(self.pixmap, Pixmap::new(width, height));
        let origin = std::mem::replace(&mut self.origin, (area.left, area.top));
        self.opened.push(Opened { under, origin, area, layered: layered.clone() });
        self.placings.push(Placing { clip: area, opacity: 1.0, ..self.placing() });
    }

    fn close(&mut self) {
        let Some(Opened { under, origin, area, layered }) = self.opened.pop() else { return };
        self.placings.pop();
        let drawn = std::mem::replace(self.pixmap, under);
        self.origin = origin;
        let (transform, opacity) = self.transform();
        let opacity = opacity * layered.opacity;
        let Some(inverse) = transform.inverse() else { return };
        let shape = layered.shape.map(|(shape, corners)| (physical(&shape, self.scale), corners.scaled(self.scale)));
        let even = transform.even_stretch();
        let table = decode_table();
        let flat = shape.as_ref().filter(|_| transform.is_identity());
        let middle = flat.map(|(shape, corners)| Middle::new(shape, corners, 0.0));
        let simply = layered.blend == Blend::Normal && opacity == 1.0;
        for y in area.top..area.bottom {
            let whole =
                middle.as_ref().map_or((area.right, area.right), |middle| middle.span(y, area.left, area.right));
            for x in area.left..area.right {
                let pixel = drawn.pixel((x - area.left) as u32, (y - area.top) as u32);
                if pixel[3] == 0 {
                    continue;
                }
                let inside = shape.is_none() || (whole.0..whole.1).contains(&x);
                if inside && simply && pixel[3] == 255 {
                    self.put(x, y, pixel);
                    continue;
                }
                let covered = shape.as_ref().filter(|_| !inside).map_or(1.0, |(shape, corners)| {
                    let Some(point) = seen_at(&inverse, x, y) else { return 0.0 };
                    let from_edge = |point: Point| corner_distance(point, shape, corners);
                    let stretch = even.unwrap_or_else(|| stretch_across(&inverse, x, y, point, from_edge));
                    coverage(from_edge(point) * stretch)
                });
                let [red, green, blue] = [0, 1, 2].map(|channel| table[pixel[channel] as usize]);
                let source = [red, green, blue, f32::from(pixel[3]) / 255.0].map(|channel| channel * covered * opacity);
                match layered.blend {
                    Blend::Normal => self.blend(x, y, source),
                    blend => self.mix(x, y, source, blend),
                }
            }
        }
    }

    fn backdrop(&mut self, rect: &Rect, radius: &Corners, blur: f32, opacity: f32) {
        let placing = self.placing();
        let area = placing.reached(rect, self.scale);
        let (left, top) = self.origin;
        let surface =
            PixelRect { left, top, right: left + self.pixmap.width as i32, bottom: top + self.pixmap.height as i32 };
        let Some(frost) = Frost::new(&area, &surface, blur * self.scale) else { return };
        let Some(inverse) = placing.transform.inverse() else { return };
        let blurred = blurred(self.pixmap, &frost);
        let table = decode_table();
        let texel = |column: i32, row: i32| {
            premultiplied(
                &blurred,
                table,
                column.clamp(0, frost.width as i32 - 1),
                row.clamp(0, frost.height as i32 - 1),
            )
        };
        let (shape, corners) = (physical(rect, self.scale), radius.scaled(self.scale));
        let even = placing.transform.even_stretch();
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let Some(point) = seen_at(&inverse, x, y) else { continue };
                if placing.within.is_some_and(|within| !within.contains(point)) {
                    continue;
                }
                let from_edge = |point: Point| corner_distance(point, &shape, &corners);
                let stretch = even.unwrap_or_else(|| stretch_across(&inverse, x, y, point, from_edge));
                let covered = coverage(from_edge(point) * stretch) * opacity * placing.opacity;
                if covered <= 0.0 {
                    continue;
                }
                let (x, y) = (x - left, y - top);
                let place = |at: i32, from: i32| ((at - from) as f32 + 0.5) / frost.step as f32 - 0.5;
                let shown = bilinear(&texel, place(x, frost.from[0]), place(y, frost.from[1]));
                let at = ((y as u32 * self.pixmap.width + x as u32) * 4) as usize;
                let under = premultiplied(self.pixmap, table, x, y);
                let mixed = std::array::from_fn(|channel| under[channel] * (1.0 - covered) + shown[channel] * covered);
                self.pixmap.data[at..at + 4].copy_from_slice(&encoded(mixed));
            }
        }
    }

    fn mix(&mut self, x: i32, y: i32, source: [f32; 4], blend: Blend) {
        let table = decode_table();
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        let at = ((y as u32 * self.pixmap.width + x as u32) * 4) as usize;
        let under = &mut self.pixmap.data[at..at + 4];
        for channel in 0..3 {
            let (over, below) = (source[channel], table[under[channel] as usize]);
            let mixed = match blend {
                Blend::Multiply => over * below + below * (1.0 - source[3]),
                Blend::Screen => over + below * (1.0 - over),
                Blend::Add => over + below,
                Blend::Erase => below * (1.0 - source[3]),
                Blend::Normal => over + below * (1.0 - source[3]),
            };
            under[channel] = encode(mixed.clamp(0.0, 1.0));
        }
        if blend != Blend::Multiply {
            let left = f32::from(under[3]) / 255.0 * (1.0 - source[3]);
            let alpha = if blend == Blend::Erase { left } else { source[3] + left };
            under[3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    fn bounds(&self, local: &Rect) -> PixelRect {
        let Placing { clip, transform, .. } = self.placing();
        let Some(shown) = transform.bounds(local) else { return clip };
        PixelRect {
            left: shown.x.floor() as i32,
            top: shown.y.floor() as i32,
            right: shown.right().ceil() as i32,
            bottom: shown.bottom().ceil() as i32,
        }
        .intersect(&clip)
    }

    fn draw(&mut self, command: &DrawCommand) {
        match command {
            DrawCommand::Rect { rect, fill, radius, border } => self.rect(rect, Fill::Solid(*fill), radius, *border),
            DrawCommand::Gradient { rect, gradient, radius } => {
                self.rect(rect, Fill::Gradient(*gradient), radius, None)
            }
            DrawCommand::Text { rect, content, color, part } => self.text(rect, content, *color, part.as_ref()),
            DrawCommand::Image { rect, source, radius } => self.image(rect, source, radius),
            DrawCommand::Shadow { rect, color, radius, blur } => self.shadow(rect, *color, radius, *blur),
            DrawCommand::Strokes { corner, strokes } => {
                strokes.all().iter().for_each(|stroke| self.stroke(*corner, stroke));
            }
            DrawCommand::PushClip(rect) => self.placings.push(self.placing().clipped(rect, self.scale)),
            DrawCommand::PushTransform { transform, opacity, still } => {
                self.placings.push(self.placing().transformed(*transform, *opacity, *still, self.scale));
            }
            DrawCommand::PopClip | DrawCommand::PopTransform => {
                if self.placings.len() > 1 {
                    self.placings.pop();
                }
            }
            DrawCommand::PushEffect(_) | DrawCommand::PopEffect => {}
            DrawCommand::Backdrop { rect, radius, blur, opacity } => self.backdrop(rect, radius, *blur, *opacity),
            DrawCommand::PushLayer(layered) => self.open(layered),
            DrawCommand::PopLayer => self.close(),
        }
    }

    fn rect(&mut self, rect: &Rect, fill: Fill, radius: &Corners, border: Option<Border>) {
        let scale = self.scale;
        let (transform, opacity) = self.transform();
        let Some(inverse) = transform.inverse() else { return };
        let local = Rect::new(rect.x * scale, rect.y * scale, rect.width * scale, rect.height * scale);
        let fade = |color: Color| color.linear_premultiplied().map(|channel| channel * opacity);
        let (from, to, angle) = match fill {
            Fill::Solid(color) => (fade(color), fade(color), 0.0),
            Fill::Gradient(gradient) => (fade(gradient.from), fade(gradient.to), gradient.angle),
        };
        let graded = matches!(fill, Fill::Gradient(_));
        let center = local.center();
        let (border_width, sides) = match border {
            Some(border) => {
                let colors = border.colors;
                (border.width * scale, [fade(colors.top), fade(colors.right), fade(colors.bottom), fade(colors.left)])
            }
            None => (0.0, [[0.0; 4]; 4]),
        };
        let area = self.placing().cut(shape_area(&local, transform.least_stretch(&local)));
        let bounds = self.bounds(&area);
        let even = transform.even_stretch();
        let corners = radius.scaled(scale);
        let plain = (!graded && transform.is_identity()).then(|| Middle::new(&local, &corners, border_width));
        let shade = |x: i32, y: i32| {
            let Some(point) = seen_at(&inverse, x, y) else { return [0.0; 4] };
            if !area.contains(point) {
                return [0.0; 4];
            }
            let from_edge = |point: Point| corner_distance(point, &local, &corners);
            let distance = from_edge(point);
            let stretch = even.unwrap_or_else(|| stretch_across(&inverse, x, y, point, from_edge));
            let outer = coverage(distance * stretch);
            if outer <= 0.0 {
                return [0.0; 4];
            }
            let inner = if border_width > 0.0 { coverage((distance + border_width) * stretch) } else { outer };
            let edge = sides[border_side(point, &local)];
            let along = match graded {
                true => Gradient::along(angle, point.x - center.x, point.y - center.y, local.width, local.height),
                false => 0.0,
            };
            let fill: [f32; 4] = std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * along);
            let edge: [f32; 4] = std::array::from_fn(|channel| edge[channel] + fill[channel] * (1.0 - edge[3]));
            std::array::from_fn(|channel| fill[channel] * inner + edge[channel] * (outer - inner))
        };
        for y in bounds.top..bounds.bottom {
            let (first, last, source) = match &plain {
                Some(middle) => {
                    let (first, last) = middle.span(y, bounds.left, bounds.right);
                    let level = if first < last { (first, last) } else { middle.level(y, bounds.left, bounds.right) };
                    (level.0, level.1, if first < last { from } else { shade(level.0, y) })
                }
                None => (bounds.right, bounds.right, from),
            };
            self.fill(y, first, last, source);
            for x in (bounds.left..first).chain(last..bounds.right) {
                self.blend(x, y, shade(x, y));
            }
        }
    }

    fn shadow(&mut self, rect: &Rect, color: Color, radius: &Corners, blur: f32) {
        let scale = self.scale;
        let (transform, opacity) = self.transform();
        let Some(inverse) = transform.inverse() else { return };
        let local = Rect::new(rect.x * scale, rect.y * scale, rect.width * scale, rect.height * scale);
        let fill = color.linear_premultiplied().map(|channel| channel * opacity);
        let corners = radius.scaled(scale);
        let area = self.placing().cut(shadow_area(&local, blur * scale, transform.least_stretch(&local)));
        let bounds = self.bounds(&area);
        let even = transform.even_stretch();
        for y in bounds.top..bounds.bottom {
            for x in bounds.left..bounds.right {
                let Some(point) = seen_at(&inverse, x, y) else { continue };
                if !area.contains(point) {
                    continue;
                }
                let from_edge = |point: Point| corner_distance(point, &local, &corners);
                let distance = from_edge(point);
                let stretch = even.unwrap_or_else(|| stretch_across(&inverse, x, y, point, from_edge));
                let strength = shadow_coverage(distance * stretch, blur * scale * stretch);
                if strength > 0.0 {
                    self.blend(x, y, fill.map(|channel| channel * strength));
                }
            }
        }
    }

    fn stroke(&mut self, corner: Point, stroke: &Stroke) {
        let Placing { clip, within, transform, opacity, .. } = self.placing();
        let Some((bounds, inverse)) = stroke.bounds().zip(transform.inverse()) else { return };
        let bounds = physical(&bounds.translate(corner), self.scale);
        let stretch = transform.least_stretch(&bounds);
        if self.bounds(&self.placing().cut(shape_area(&bounds, stretch))).is_empty() {
            return;
        }
        let even = transform.even_stretch();
        let faint = opacity * stroke.faintness(self.scale, stretch);
        let fill = stroke.color.linear_premultiplied().map(|channel| channel * faint);
        for ribbon in stroke.ribbons(corner, self.scale, stretch) {
            for piece in &ribbon.pieces {
                let mut shown = [Point::ZERO; 4];
                for (shown, corner) in shown.iter_mut().zip(piece.corners) {
                    let Some(seen) = transform.apply(corner) else { return };
                    *shown = seen;
                }
                let reach = stroke::bounds(&shown);
                let rows = (reach.y.floor() as i32).max(clip.top)..(reach.bottom().ceil() as i32).min(clip.bottom);
                for y in rows {
                    let Some((first, last)) = crossed(&shown, y as f32 + 0.5) else { continue };
                    let pixel = |edge: f32| (edge - 0.5).ceil() as i32;
                    for x in pixel(first).max(clip.left)..pixel(last).min(clip.right) {
                        let Some(point) = seen_at(&inverse, x, y) else { continue };
                        if within.is_some_and(|within| !within.contains(point)) {
                            continue;
                        }
                        let aside = |point: Point| piece.place(point)[1];
                        let stretch = even.unwrap_or_else(|| stretch_across(&inverse, x, y, point, aside));
                        let strength = ribbon.covers(piece, point, stretch);
                        self.blend(x, y, fill.map(|channel| channel * strength));
                    }
                }
            }
        }
    }

    fn texture(&mut self, local: Rect, margin: f32, texel: &Texel, density: (f32, f32), tint: [f32; 4]) {
        self.cut_texture(local, margin, texel, (density, tint), &Corners::ZERO);
    }

    fn cut_texture(
        &mut self,
        local: Rect,
        margin: f32,
        texel: &Texel,
        (density, tint): ((f32, f32), [f32; 4]),
        corners: &Corners,
    ) {
        let (transform, opacity) = self.transform();
        let Some(inverse) = transform.inverse() else { return };
        let area =
            Rect::new(local.x - margin, local.y - margin, local.width + margin * 2.0, local.height + margin * 2.0);
        let area = self.placing().cut(area);
        let bounds = self.bounds(&area);
        let (even, rounded) = (transform.even_stretch(), *corners != Corners::ZERO);
        let square = transform.is_identity()
            && density == (1.0, 1.0)
            && local.x.fract() == 0.0
            && local.y.fract() == 0.0
            && margin.fract() == 0.0;
        for y in bounds.top..bounds.bottom {
            for x in bounds.left..bounds.right {
                let [red, green, blue, alpha] = if square {
                    texel(x - local.x as i32, y - local.y as i32)
                } else {
                    let Some(point) = seen_at(&inverse, x, y) else { continue };
                    if !area.contains(point) {
                        continue;
                    }
                    let texel_x = (point.x - local.x) * density.0 - 0.5;
                    let texel_y = (point.y - local.y) * density.1 - 0.5;
                    bilinear(texel, texel_x, texel_y)
                };
                let covered = if rounded && let Some(point) = seen_at(&inverse, x, y) {
                    let from_edge = |point: Point| corner_distance(point, &local, corners);
                    let stretch = even.unwrap_or_else(|| stretch_across(&inverse, x, y, point, from_edge));
                    coverage(from_edge(point) * stretch)
                } else {
                    1.0
                };
                let alpha = alpha * tint[3] * opacity * covered;
                if alpha <= 0.0 {
                    continue;
                }
                self.blend(x, y, [red * tint[0] * alpha, green * tint[1] * alpha, blue * tint[2] * alpha, alpha]);
            }
        }
    }

    fn text(&mut self, rect: &Rect, content: &TextContent, color: Color, part: Option<&Range<usize>>) {
        let table = decode_table();
        let (transform, _) = self.transform();
        let seen = transform.is_identity().then(|| self.placing().clip.rect());
        let lettering = Lettering::new(&self.placing(), rect, content, self.scale);
        let detail = lettering.detail;
        let placed = self.fonts.place(content, rect.width, lettering.origin(rect), self.scale * detail, seen, part);
        for (rect, fill) in &placed.behind {
            self.rect(&lettering.beside(rect), Fill::Solid(*fill), &Corners::ZERO, None);
        }
        for glyph in placed.glyphs {
            let color = glyph.color.unwrap_or(color);
            let tint =
                [srgb_to_linear(color.red), srgb_to_linear(color.green), srgb_to_linear(color.blue), color.alpha];
            let mask = &glyph.mask;
            let (width, height) = (mask.width as i32, mask.height as i32);
            if width == 0 || height == 0 {
                continue;
            }
            let local = lettering.letter(glyph.x, glyph.y, mask.width, mask.height);
            let inside = |column: i32, row: i32| column >= 0 && row >= 0 && column < width && row < height;
            if mask.color {
                let texel = |column: i32, row: i32| {
                    let shown = if inside(column, row) { 1.0 } else { 0.0 };
                    let (column, row) = (column.clamp(0, width - 1), row.clamp(0, height - 1));
                    let at = ((row * width + column) * 4) as usize;
                    let pixel = &mask.data[at..at + 4];
                    [
                        table[pixel[0] as usize],
                        table[pixel[1] as usize],
                        table[pixel[2] as usize],
                        pixel[3] as f32 / 255.0 * shown,
                    ]
                };
                self.texture(local, ATLAS_MARGIN / detail, &texel, (detail, detail), [1.0, 1.0, 1.0, color.alpha]);
            } else {
                let texel = |column: i32, row: i32| {
                    let cover = if inside(column, row) {
                        mask.data[(row * width + column) as usize] as f32 / 255.0
                    } else {
                        0.0
                    };
                    [1.0, 1.0, 1.0, cover]
                };
                self.texture(local, ATLAS_MARGIN / detail, &texel, (detail, detail), tint);
            }
        }
        for (rect, fill) in &placed.over {
            self.rect(&lettering.beside(rect), Fill::Solid(fill.unwrap_or(color)), &Corners::ZERO, None);
        }
    }

    fn image(&mut self, rect: &Rect, source: &ImageSource, radius: &Corners) {
        let (left, top, width, height) = snap(rect, self.scale);
        if width == 0 || height == 0 {
            return;
        }
        let detail = picture_detail(&self.placing(), rect, (width, height), self.scale);
        let [across, down] = [width, height].map(|side| at_detail(side, detail));
        let raster;
        let textures = self.textures;
        let picture: &Pixmap = match source {
            ImageSource::Svg(svg) => {
                raster = svg.raster(across, down);
                &raster
            }
            ImageSource::Texture { id, .. } => match textures.get(id) {
                Some(texture) => texture,
                None => return,
            },
            ImageSource::Picture { picture, .. } => match Canvas::of(picture) {
                Some(canvas) => {
                    raster = canvas.shown(across, down, self.scale * detail);
                    &raster
                }
                None => return,
            },
            ImageSource::Asset { path, .. } | ImageSource::Tiled { path, .. } => {
                match textures.get(&ImageId::asset(path)) {
                    Some(texture) => texture,
                    None => return,
                }
            }
        };
        if picture.width == 0 || picture.height == 0 {
            return;
        }
        let table = decode_table();
        let (last_column, last_row) = (picture.width as i32 - 1, picture.height as i32 - 1);
        // SVG rasters have clear padding in the atlas; tiles repeat; other pictures clamp.
        let padded = matches!(source, ImageSource::Svg(_));
        let tile = match source {
            ImageSource::Tiled { tile, .. } => Some(*tile),
            _ => None,
        };
        let texel = |column: i32, row: i32| {
            let outside = column < 0 || row < 0 || column > last_column || row > last_row;
            let shown = if padded && outside { 0.0 } else { 1.0 };
            let (column, row) = match tile {
                Some(_) => (column.rem_euclid(last_column + 1), row.rem_euclid(last_row + 1)),
                None => (column.clamp(0, last_column), row.clamp(0, last_row)),
            };
            let pixel = picture.pixel(column as u32, row as u32);
            [
                table[pixel[0] as usize],
                table[pixel[1] as usize],
                table[pixel[2] as usize],
                pixel[3] as f32 / 255.0 * shown,
            ]
        };
        let local = Rect::new(left as f32, top as f32, width as f32, height as f32);
        let density = match tile {
            Some(tile) => {
                (picture.width as f32 / (tile.width * self.scale), picture.height as f32 / (tile.height * self.scale))
            }
            None => (picture.width as f32 / width as f32, picture.height as f32 / height as f32),
        };
        let margin = if padded { ATLAS_MARGIN / detail } else { 0.0 };
        self.cut_texture(local, margin, &texel, (density, [1.0; 4]), &radius.scaled(self.scale));
    }
}

#[cfg(test)]
mod tests {
    use super::{ENCODE_BUCKETS, decode_table, encode, encode_exactly, encoding};

    #[test]
    fn the_quick_encoding_is_the_exact_one_and_gives_back_what_was_decoded() {
        let steps = ENCODE_BUCKETS as u32 * 64;
        for step in 0..=steps {
            let channel = step as f32 / steps as f32;
            assert_eq!(encode(channel), encode_exactly(channel), "at {channel}");
        }
        let table = decode_table();
        for value in 0..=255u8 {
            assert_eq!(encode(table[usize::from(value)]), value);
            assert_eq!((f32::from(value) / 255.0 * 255.0).round() as u8, value);
        }
        for least in encoding().least {
            for bits in least.to_bits().saturating_sub(2)..=least.to_bits() + 2 {
                let channel = f32::from_bits(bits);
                assert_eq!(encode(channel), encode_exactly(channel), "at {channel}");
            }
        }
    }
}
