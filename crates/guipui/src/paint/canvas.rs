//! Pictures an application draws itself, with a `Painter` and `Path`s.

use std::any::Any;
use std::fmt;
use std::panic::Location;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use resvg::tiny_skia::{self, FillRule, LineCap, LineJoin, Mask, PathBuilder, Stroke, Transform};

use crate::geometry::{Point, Rect, Size};
use crate::paint::Color;
use crate::paint::image::{Pixmap, Svg};
use crate::paint::raster::{coverage, decode_table, encode, rounded_rect_distance};
use crate::profile::{self, Phase};

static NEXT_CANVAS: AtomicU64 = AtomicU64::new(1);

type Paint = Arc<dyn Fn(&mut Painter) + Send + Sync>;

struct State {
    picture: Arc<Pixmap>,
    revision: u64,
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

struct Shared {
    id: u64,
    made_at: &'static Location<'static>,
    recipe: Option<Recipe>,
    state: Mutex<State>,
}

/// A picture to draw on. A clone is the same picture, and only that is equal to it.
#[derive(Clone)]
pub struct Canvas {
    shared: Arc<Shared>,
}

impl PartialEq for Canvas {
    fn eq(&self, other: &Canvas) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }
}

impl Eq for Canvas {}

impl fmt::Debug for Canvas {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "Canvas({})", self.shared.id)
    }
}

fn clear_picture(width: u32, height: u32) -> Pixmap {
    Pixmap::picture(width, height, vec![0; width as usize * height as usize * 4])
}

impl Canvas {
    #[track_caller]
    fn with(picture: Pixmap, paint: Option<Paint>, recipe: Option<Recipe>) -> Canvas {
        let state = State { picture: Arc::new(picture), revision: 0, paint, painted: None, paints: 0 };
        let id = NEXT_CANVAS.fetch_add(1, Ordering::Relaxed);
        Canvas { shared: Arc::new(Shared { id, made_at: Location::caller(), recipe, state: Mutex::new(state) }) }
    }

    #[track_caller]
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas::with(clear_picture(width, height), None, None)
    }

    #[track_caller]
    pub(crate) fn painted<Deps: PartialEq + Send + Sync + 'static>(
        deps: Deps,
        paint: fn(&mut Painter, &Deps),
    ) -> Canvas {
        let painting: Arc<Painting<Deps>> = Arc::new((paint, deps));
        let drawn = painting.clone();
        let recipe = Recipe { made: painting, alike: alike::<Deps> };
        Canvas::with(clear_picture(0, 0), Some(Arc::new(move |painter| (drawn.0)(painter, &drawn.1))), Some(recipe))
    }

    pub(crate) fn paints_alike(&self, other: &Canvas) -> bool {
        match (&self.shared.recipe, &other.shared.recipe) {
            (Some(mine), Some(theirs)) => (mine.alike)(&*mine.made, &*theirs.made),
            _ => false,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.shared.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The same for every copy of this canvas, and for no other.
    pub fn id(&self) -> u64 {
        self.shared.id
    }

    /// Goes up each time it's drawn into.
    pub fn revision(&self) -> u64 {
        self.state().revision
    }

    /// In its own pixels. Nothing for one made by `painted`, which has the size it's shown at.
    pub fn size(&self) -> Size {
        let state = self.state();
        match state.paint {
            Some(_) => Size::ZERO,
            None => Size::new(state.picture.width as f32, state.picture.height as f32),
        }
    }

    /// Draws into it. Build the interface again afterwards for it to show.
    pub fn draw<Drawn>(&self, draw: impl FnOnce(&mut Painter) -> Drawn) -> Drawn {
        let mut state = self.state();
        state.revision += 1;
        let mut painter = Painter { pixmap: Arc::make_mut(&mut state.picture), scale: 1.0 };
        draw(&mut painter)
    }

    /// What's in it, or what was last shown of one made by `painted`.
    pub fn picture(&self) -> Arc<Pixmap> {
        self.state().picture.clone()
    }

    /// What to show in this many pixels, painted first if it has changed. For a renderer.
    pub fn shown(&self, width: u32, height: u32, scale: f32) -> Arc<Pixmap> {
        let mut state = self.state();
        let Some(paint) = state.paint.clone() else { return state.picture.clone() };
        let sized = (state.picture.width, state.picture.height) == (width, height);
        if !sized || state.painted != Some((state.revision, scale)) {
            let _timing = profile::time_named(Phase::Paint, || self.place_made().into());
            let mut picture = clear_picture(width, height);
            paint(&mut Painter { pixmap: &mut picture, scale });
            state.picture = Arc::new(picture);
            state.painted = Some((state.revision, scale));
            state.paints += 1;
        }
        state.picture.clone()
    }

    fn place_made(&self) -> String {
        let made_at = self.shared.made_at;
        let file = made_at.file().rsplit(['/', '\\']).next().unwrap_or_default();
        format!("{file}:{}", made_at.line())
    }

    /// How many times one made by `painted` has been, for a test.
    pub fn paints(&self) -> u64 {
        self.state().paints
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

impl Painter<'_> {
    pub fn size(&self) -> Size {
        Size::new(self.pixmap.width as f32 / self.scale, self.pixmap.height as f32 / self.scale)
    }

    /// How many pixels there are to one of the units it's drawn in.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Straight alpha, sRGB encoded.
    pub fn pixels(&mut self) -> &mut Pixmap {
        self.pixmap
    }

    pub fn clear(&mut self, color: Color) {
        let pixel = [color.red, color.green, color.blue, color.alpha].map(|channel| (channel * 255.0).round() as u8);
        self.pixmap.data.as_chunks_mut::<4>().0.fill(pixel);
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
        let left = (reach.x.floor() as i32).max(0);
        let top = (reach.y.floor() as i32).max(0);
        let right = (reach.right().ceil() as i32).min(self.pixmap.width as i32);
        let bottom = (reach.bottom().ceil() as i32).min(self.pixmap.height as i32);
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
        for y in top.max(0)..(top + height).min(self.pixmap.height as i32) {
            for x in left.max(0)..(left + width).min(self.pixmap.width as i32) {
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
