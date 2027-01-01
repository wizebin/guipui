//! Pictures an application draws itself, with a `Painter` and `Path`s.

use std::any::Any;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::fmt;
use std::panic::Location;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use resvg::tiny_skia::{self, FillRule, LineCap, LineJoin, Mask, PathBuilder, Stroke, Transform};

use crate::geometry::{Point, Rect, Size};
use crate::paint::Color;
use crate::paint::image::{Pixmap, Svg};
use crate::paint::picture::Picture;
use crate::paint::raster::{PixelRect, coverage, decode_table, encode, rounded_rect_distance};
use crate::profile::{self, Phase};

/// A renderer that's further behind than this many is sent all of it.
const MOST_PARTS: usize = 256;

type Paint = Arc<dyn Fn(&mut Painter) + Send + Sync>;

struct State {
    picture: Arc<Pixmap>,
    /// Each part that was drawn on, and the revision that was.
    parts: VecDeque<(u64, PixelRect)>,
    /// The last revision whose part is no longer among those.
    forgotten: u64,
    paint: Option<Paint>,
    painted: Option<(u64, f32)>,
    paints: u64,
}

struct Recipe {
    made: Arc<dyn Any + Send + Sync>,
    alike: fn(&dyn Any, &dyn Any) -> bool,
}

type Painting<Deps> = (fn(&mut Painter, &Deps), Deps);

fn alike<Deps: PartialEq + 'static>(mine: &dyn Any, theirs: &dyn Any) -> bool {
    match (mine.downcast_ref::<Painting<Deps>>(), theirs.downcast_ref::<Painting<Deps>>()) {
        (Some((paint, deps)), Some((other_paint, other_deps))) => {
            std::ptr::fn_addr_eq(*paint, *other_paint) && deps == other_deps
        }
        _ => false,
    }
}

struct Pixels {
    made_at: &'static Location<'static>,
    recipe: Option<Recipe>,
    state: Mutex<State>,
}

impl PartialEq for Pixels {
    fn eq(&self, other: &Pixels) -> bool {
        match (&self.recipe, &other.recipe) {
            (Some(mine), Some(theirs)) => (mine.alike)(&*mine.made, &*theirs.made),
            _ => false,
        }
    }
}

/// A `Picture` to draw on with a `Painter`. A clone is the same one, and only that is equal to it.
#[derive(Clone, PartialEq, Eq)]
pub struct Canvas(Picture);

impl fmt::Debug for Canvas {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "Canvas({})", self.id())
    }
}

/// With these pixels in it.
impl From<Pixmap> for Canvas {
    #[track_caller]
    fn from(pixmap: Pixmap) -> Canvas {
        Canvas::with(if pixmap.premultiplied { pixmap.to_straight() } else { pixmap }, None, None)
    }
}

/// To show it anywhere a picture can be.
impl From<&Canvas> for Picture {
    fn from(canvas: &Canvas) -> Picture {
        canvas.0.clone()
    }
}

fn clear_picture(width: u32, height: u32) -> Pixmap {
    Pixmap::picture(width, height, vec![0; width as usize * height as usize * 4])
}

impl Canvas {
    #[track_caller]
    fn with(picture: Pixmap, paint: Option<Paint>, recipe: Option<Recipe>) -> Canvas {
        let size = Size::new(picture.width as f32, picture.height as f32);
        let (parts, picture) = (VecDeque::new(), Arc::new(picture));
        let state = State { picture, parts, forgotten: 0, paint, painted: None, paints: 0 };
        Canvas(Picture::new(Pixels { made_at: Location::caller(), recipe, state: Mutex::new(state) }).sized(size))
    }

    /// In pixels, with nothing in it.
    #[track_caller]
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas::with(clear_picture(width, height), None, None)
    }

    /// Painted for each size it's shown at. Keep it, or use `guipui::element::painted`, which does.
    #[track_caller]
    pub fn painted<Deps: PartialEq + Send + Sync + 'static>(deps: Deps, paint: fn(&mut Painter, &Deps)) -> Canvas {
        let painting: Arc<Painting<Deps>> = Arc::new((paint, deps));
        let drawn = painting.clone();
        let recipe = Recipe { made: painting, alike: alike::<Deps> };
        Canvas::with(clear_picture(0, 0), Some(Arc::new(move |painter| (drawn.0)(painter, &drawn.1))), Some(recipe))
    }

    /// The one that this picture is, if it is one, for a renderer.
    pub fn of(picture: &Picture) -> Option<Canvas> {
        picture.what::<Pixels>().is_some().then(|| Canvas(picture.clone()))
    }

    fn pixels(&self) -> &Pixels {
        self.0.what().expect("a canvas is made with its pixels")
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.pixels().state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same for every copy of this canvas, and for no other.
    pub fn id(&self) -> u64 {
        self.0.id()
    }

    /// Goes up each time it's drawn on.
    pub fn revision(&self) -> u64 {
        self.0.revision()
    }

    /// In its own pixels. Nothing for one that's `painted`, which has the size it's shown at.
    pub fn size(&self) -> Size {
        self.0.size()
    }

    /// Draws on it. Build the interface again afterwards for it to show.
    pub fn draw<Drawn>(&self, draw: impl FnOnce(&mut Painter) -> Drawn) -> Drawn {
        let mut drawing = Drawing { canvas: self, state: self.state(), part: None };
        let pixmap = Arc::make_mut(&mut drawing.state.picture);
        let shape = (pixmap.width, pixmap.height, pixmap.premultiplied);
        let mut painter = Painter::new(pixmap, 1.0);
        let drawn = draw(&mut painter);
        let now = (painter.pixmap.width, painter.pixmap.height, painter.pixmap.premultiplied);
        assert_eq!(now, shape, "a canvas stays as large as it was made: make another with `Canvas::from`");
        drawing.part = Some(painter.touched);
        drawn
    }

    /// Puts other pixels in place of a part of it, from this corner. What would be outside of it is left out.
    pub fn write(&self, x: u32, y: u32, pixels: &Pixmap) {
        let mut state = self.state();
        let picture = Arc::make_mut(&mut state.picture);
        let width = pixels.width.min(picture.width.saturating_sub(x));
        let height = pixels.height.min(picture.height.saturating_sub(y));
        let straight = if pixels.premultiplied { Cow::Owned(pixels.to_straight()) } else { Cow::Borrowed(pixels) };
        let long = (width * 4) as usize;
        for row in 0..if width > 0 { height } else { 0 } {
            let (from, to) = ((row * pixels.width * 4) as usize, (((y + row) * picture.width + x) * 4) as usize);
            picture.data[to..to + long].copy_from_slice(&straight.data[from..from + long]);
        }
        let [left, top, right, bottom] = [x, y, x + width, y + height].map(|side| side as i32);
        self.wrote(&mut state, PixelRect { left, top, right, bottom });
    }

    fn wrote(&self, state: &mut State, part: PixelRect) {
        if part.is_empty() {
            return;
        }
        self.0.changed();
        state.parts.push_back((self.0.revision(), part));
        if state.parts.len() > MOST_PARTS
            && let Some((revision, _)) = state.parts.pop_front()
        {
            state.forgotten = revision;
        }
    }

    /// The parts that were drawn on since it was at this revision, or None if all of it may be
    /// different. For a renderer.
    pub fn written_since(&self, revision: u64) -> Option<Vec<PixelRect>> {
        let state = self.state();
        let newer = state.parts.iter().filter(|(wrote, _)| *wrote > revision).map(|(_, part)| *part);
        (state.paint.is_none() && revision >= state.forgotten).then(|| {
            let parts: Vec<PixelRect> = newer.collect();
            // Where many overlap, all of it at once is less to send.
            let all = parts.iter().fold(PixelRect::default(), |all, part| all.union(part));
            if parts.iter().map(PixelRect::area).sum::<u64>() <= all.area() { parts } else { vec![all] }
        })
    }

    /// What's in it, or what was last shown of one that's `painted`.
    pub fn pixmap(&self) -> Arc<Pixmap> {
        self.state().picture.clone()
    }

    /// What to show in this many pixels, painted first if it has changed. For a renderer.
    pub fn shown(&self, width: u32, height: u32, scale: f32) -> Arc<Pixmap> {
        let mut state = self.state();
        let Some(paint) = state.paint.clone() else { return state.picture.clone() };
        let sized = (state.picture.width, state.picture.height) == (width, height);
        if !sized || state.painted != Some((self.revision(), scale)) {
            let _timing = profile::time_named(Phase::Paint, || self.place_made().into());
            let mut picture = clear_picture(width, height);
            paint(&mut Painter::new(&mut picture, scale));
            state.picture = Arc::new(picture);
            state.painted = Some((self.revision(), scale));
            state.paints += 1;
        }
        state.picture.clone()
    }

    fn place_made(&self) -> String {
        let made_at = self.pixels().made_at;
        let file = made_at.file().rsplit(['/', '\\']).next().unwrap_or_default();
        format!("{file}:{}", made_at.line())
    }

    /// How many times one that's `painted` has been, for a test.
    pub fn paints(&self) -> u64 {
        self.state().paints
    }
}

/// A canvas as it's drawn on. If that's cut short, all of it may have changed.
struct Drawing<'canvas> {
    canvas: &'canvas Canvas,
    state: MutexGuard<'canvas, State>,
    part: Option<PixelRect>,
}

impl Drop for Drawing<'_> {
    fn drop(&mut self) {
        let part = self.part.unwrap_or_else(|| PixelRect::whole(&self.state.picture));
        self.canvas.wrote(&mut self.state, part);
    }
}

#[derive(Clone, Debug, Default)]
pub struct Path(PathBuilder);

impl Path {
    pub fn new() -> Path {
        Path::default()
    }

    /// Straight lines from each point to the next.
    pub fn through(points: &[Point]) -> Path {
        let mut path = Path::new();
        for (index, point) in points.iter().enumerate() {
            if index == 0 {
                path.move_to(*point);
            } else {
                path.line_to(*point);
            }
        }
        path
    }

    pub fn polygon(points: &[Point]) -> Path {
        let mut path = Path::through(points);
        path.close();
        path
    }

    pub(crate) fn finished(&self) -> Option<tiny_skia::Path> {
        self.0.clone().finish()
    }

    pub fn move_to(&mut self, to: Point) {
        self.0.move_to(to.x, to.y);
    }

    pub fn line_to(&mut self, to: Point) {
        self.0.line_to(to.x, to.y);
    }

    pub fn quad_to(&mut self, control: Point, to: Point) {
        self.0.quad_to(control.x, control.y, to.x, to.y);
    }

    pub fn curve_to(&mut self, first: Point, second: Point, to: Point) {
        self.0.cubic_to(first.x, first.y, second.x, second.y, to.x, to.y);
    }

    pub fn close(&mut self) {
        self.0.close();
    }
}

pub struct Painter<'a> {
    pixmap: &'a mut Pixmap,
    scale: f32,
    /// What has been drawn on, all in one.
    touched: PixelRect,
}

fn segment_distance(point: Point, from: Point, to: Point) -> f32 {
    let along = Point::new(to.x - from.x, to.y - from.y);
    let length_squared = along.x * along.x + along.y * along.y;
    let offset = Point::new(point.x - from.x, point.y - from.y);
    let reach = if length_squared > 0.0 {
        ((offset.x * along.x + offset.y * along.y) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Point::new(offset.x - along.x * reach, offset.y - along.y * reach).length()
}

impl<'a> Painter<'a> {
    fn new(pixmap: &'a mut Pixmap, scale: f32) -> Painter<'a> {
        Painter { pixmap, scale, touched: PixelRect::default() }
    }

    fn whole(&self) -> PixelRect {
        PixelRect::whole(self.pixmap)
    }

    /// As much of this as there is, which is about to be drawn on.
    fn touch(&mut self, part: PixelRect) -> PixelRect {
        let part = part.intersect(&self.whole());
        self.touched = self.touched.union(&part);
        part
    }

    pub fn size(&self) -> Size {
        Size::new(self.pixmap.width as f32 / self.scale, self.pixmap.height as f32 / self.scale)
    }

    /// How many pixels there are to one of the units it's drawn in.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Straight alpha, sRGB encoded. Change what's in it, but not its size.
    pub fn pixels(&mut self) -> &mut Pixmap {
        self.touch(self.whole());
        self.pixmap
    }

    pub fn clear(&mut self, color: Color) {
        let pixel = [color.red, color.green, color.blue, color.alpha].map(|channel| (channel * 255.0).round() as u8);
        self.pixels().data.as_chunks_mut::<4>().0.fill(pixel);
    }

    fn blend(&mut self, x: i32, y: i32, source: [f32; 4]) {
        if source[3] <= 0.0 {
            return;
        }
        let at = ((y as u32 * self.pixmap.width + x as u32) * 4) as usize;
        let under = &mut self.pixmap.data[at..at + 4];
        if source[3] >= 1.0 {
            under.copy_from_slice(&[encode(source[0]), encode(source[1]), encode(source[2]), 255]);
            return;
        }
        let table = decode_table();
        let kept = f32::from(under[3]) / 255.0 * (1.0 - source[3]);
        let alpha = source[3] + kept;
        for channel in 0..3 {
            under[channel] = encode((source[channel] + table[usize::from(under[channel])] * kept) / alpha);
        }
        under[3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    fn shade(&mut self, reach: Rect, color: Color, distance: impl Fn(Point) -> f32) {
        let ink = color.linear_premultiplied();
        let (left, top) = (reach.x.floor() as i32, reach.y.floor() as i32);
        let (right, bottom) = (reach.right().ceil() as i32, reach.bottom().ceil() as i32);
        let PixelRect { left, top, right, bottom } = self.touch(PixelRect { left, top, right, bottom });
        for y in top..bottom {
            for x in left..right {
                let cover = coverage(distance(Point::new(x as f32 + 0.5, y as f32 + 0.5)));
                if cover > 0.0 {
                    self.blend(x, y, ink.map(|channel| channel * cover));
                }
            }
        }
    }

    fn physical(&self, rect: Rect) -> Rect {
        Rect::new(rect.x * self.scale, rect.y * self.scale, rect.width * self.scale, rect.height * self.scale)
    }

    pub fn rect(&mut self, rect: Rect, radius: f32, color: Color) {
        let shape = self.physical(rect);
        let radius = radius * self.scale;
        let reach = Rect::new(shape.x - 1.0, shape.y - 1.0, shape.width + 2.0, shape.height + 2.0);
        self.shade(reach, color, |point| rounded_rect_distance(point, &shape, radius));
    }

    pub fn outline(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        let shape = self.physical(rect);
        let (radius, width) = (radius * self.scale, width * self.scale);
        let reach = Rect::new(shape.x - 1.0, shape.y - 1.0, shape.width + 2.0, shape.height + 2.0);
        self.shade(reach, color, |point| {
            let distance = rounded_rect_distance(point, &shape, radius);
            distance.max(-distance - width)
        });
    }

    pub fn circle(&mut self, center: Point, radius: f32, color: Color) {
        let middle = Point::new(center.x * self.scale, center.y * self.scale);
        let radius = radius * self.scale;
        let side = radius * 2.0 + 2.0;
        let reach = Rect::new(middle.x - radius - 1.0, middle.y - radius - 1.0, side, side);
        self.shade(reach, color, |point| Point::new(point.x - middle.x, point.y - middle.y).length() - radius);
    }

    pub fn line(&mut self, from: Point, to: Point, width: f32, color: Color) {
        let from = Point::new(from.x * self.scale, from.y * self.scale);
        let to = Point::new(to.x * self.scale, to.y * self.scale);
        let half = width * self.scale * 0.5;
        let grow = half + 1.0;
        let reach = Rect::new(
            from.x.min(to.x) - grow,
            from.y.min(to.y) - grow,
            (from.x - to.x).abs() + grow * 2.0,
            (from.y - to.y).abs() + grow * 2.0,
        );
        self.shade(reach, color, |point| segment_distance(point, from, to) - half);
    }

    /// Straight lines from each point to the next, with round ends.
    pub fn path(&mut self, points: &[Point], width: f32, color: Color) {
        if let [only] = points {
            self.circle(*only, width * 0.5, color);
        }
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, color);
        }
    }

    pub fn fill(&mut self, path: &Path, color: Color) {
        self.fill_with(path, |_| color);
    }

    pub fn fill_with(&mut self, path: &Path, color: impl Fn(Point) -> Color) {
        if let Some(outline) = path.0.clone().finish() {
            self.cover(outline, color);
        }
    }

    /// Along the outline, half its width to each side.
    pub fn stroke(&mut self, path: &Path, width: f32, color: Color) {
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        if let Some(outline) = path.0.clone().finish().and_then(|path| path.stroke(&stroke, self.scale)) {
            self.cover(outline, |_| color);
        }
    }

    fn cover(&mut self, outline: tiny_skia::Path, color: impl Fn(Point) -> Color) {
        let bounds = outline.bounds();
        let left = ((bounds.left() * self.scale).floor() - 1.0).max(0.0);
        let top = ((bounds.top() * self.scale).floor() - 1.0).max(0.0);
        let right = ((bounds.right() * self.scale).ceil() + 1.0).min(self.pixmap.width as f32);
        let bottom = ((bounds.bottom() * self.scale).ceil() + 1.0).min(self.pixmap.height as f32);
        if right <= left || bottom <= top {
            return;
        }
        self.touch(PixelRect { left: left as i32, top: top as i32, right: right as i32, bottom: bottom as i32 });
        let Some(mut mask) = Mask::new((right - left) as u32, (bottom - top) as u32) else { return };
        let place = Transform::from_row(self.scale, 0.0, 0.0, self.scale, -left, -top);
        mask.fill_path(&outline, FillRule::Winding, true, place);
        let width = mask.width() as usize;
        for (index, cover) in mask.data().iter().enumerate().filter(|(_, cover)| **cover > 0) {
            let (x, y) = (left + (index % width) as f32, top + (index / width) as f32);
            let ink = color(Point::new((x + 0.5) / self.scale, (y + 0.5) / self.scale)).linear_premultiplied();
            self.blend(x as i32, y as i32, ink.map(|channel| channel * f32::from(*cover) / 255.0));
        }
    }

    pub fn picture(&mut self, picture: &Pixmap, at: Point) {
        self.picture_in(picture, Rect::new(at.x, at.y, picture.width as f32, picture.height as f32));
    }

    pub fn picture_in(&mut self, picture: &Pixmap, rect: Rect) {
        let straight;
        let picture = if picture.premultiplied {
            straight = picture.to_straight();
            &straight
        } else {
            picture
        };
        if picture.width == 0 || picture.height == 0 {
            return;
        }
        let shape = self.physical(rect);
        let left = shape.x.round() as i32;
        let top = shape.y.round() as i32;
        let (width, height) = (shape.width.round() as i32, shape.height.round() as i32);
        let table = decode_table();
        let exact = (width, height) == (picture.width as i32, picture.height as i32);
        let (across, down) = (picture.width as f32 / width.max(1) as f32, picture.height as f32 / height.max(1) as f32);
        let texel = |column: i32, row: i32| {
            let column = column.clamp(0, picture.width as i32 - 1) as u32;
            let row = row.clamp(0, picture.height as i32 - 1) as u32;
            let [red, green, blue, alpha] = picture.pixel(column, row);
            let alpha = f32::from(alpha) / 255.0;
            [
                table[usize::from(red)] * alpha,
                table[usize::from(green)] * alpha,
                table[usize::from(blue)] * alpha,
                alpha,
            ]
        };
        let part = self.touch(PixelRect { left, top, right: left + width, bottom: top + height });
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                let source = if exact {
                    texel(x - left, y - top)
                } else {
                    let (texel_x, texel_y) =
                        ((x - left) as f32 * across + across * 0.5 - 0.5, (y - top) as f32 * down + down * 0.5 - 0.5);
                    let (column, row) = (texel_x.floor(), texel_y.floor());
                    let (right_share, lower_share) = (texel_x - column, texel_y - row);
                    let (column, row) = (column as i32, row as i32);
                    let corners = [
                        (texel(column, row), (1.0 - right_share) * (1.0 - lower_share)),
                        (texel(column + 1, row), right_share * (1.0 - lower_share)),
                        (texel(column, row + 1), (1.0 - right_share) * lower_share),
                        (texel(column + 1, row + 1), right_share * lower_share),
                    ];
                    let mut sum = [0.0; 4];
                    for (value, weight) in corners {
                        for channel in 0..4 {
                            sum[channel] += value[channel] * weight;
                        }
                    }
                    sum
                };
                self.blend(x, y, source);
            }
        }
    }

    pub fn svg(&mut self, svg: &Svg, rect: Rect) {
        let shape = self.physical(rect);
        let raster = svg.raster(shape.width.round() as u32, shape.height.round() as u32);
        let at = Point::new(shape.x.round() / self.scale, shape.y.round() / self.scale);
        let size = Size::new(raster.width as f32 / self.scale, raster.height as f32 / self.scale);
        self.picture_in(&raster, Rect::new(at.x, at.y, size.width, size.height));
    }
}
