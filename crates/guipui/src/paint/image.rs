use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Cursor, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use resvg::tiny_skia;
use resvg::usvg;
use resvg::usvg::filter::Kind;

use crate::geometry::{Rect, Size};
use crate::paint::canvas::Canvas;
use crate::paint::{Color, linear_to_srgb, srgb_to_linear};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageId(pub u64);

impl ImageId {
    pub fn asset(path: &str) -> ImageId {
        ImageId(crate::id::NodeId::ROOT.keyed(path).0)
    }
}

pub type Textures = HashMap<ImageId, Pixmap>;

#[derive(Clone)]
pub enum ImageSource {
    Svg(Arc<Svg>),
    Texture { id: ImageId, size: Size },
    Asset { path: Arc<str>, size: Size },
    Tiled { path: Arc<str>, tile: Size },
    Canvas { canvas: Canvas, revision: u64 },
}

impl ImageSource {
    pub fn size(&self) -> Size {
        match self {
            ImageSource::Svg(svg) => svg.size(),
            ImageSource::Texture { size, .. } | ImageSource::Asset { size, .. } => *size,
            ImageSource::Tiled { .. } => Size::ZERO,
            ImageSource::Canvas { canvas, .. } => canvas.size(),
        }
    }
}

impl PartialEq for ImageSource {
    fn eq(&self, other: &ImageSource) -> bool {
        match (self, other) {
            (ImageSource::Svg(mine), ImageSource::Svg(theirs)) => Arc::ptr_eq(mine, theirs),
            (ImageSource::Texture { id, size }, ImageSource::Texture { id: other_id, size: other_size }) => {
                id == other_id && size == other_size
            }
            (ImageSource::Asset { path, size }, ImageSource::Asset { path: other_path, size: other_size }) => {
                path == other_path && size == other_size
            }
            (ImageSource::Tiled { path, tile }, ImageSource::Tiled { path: other_path, tile: other_tile }) => {
                path == other_path && tile == other_tile
            }
            (
                ImageSource::Canvas { canvas, revision },
                ImageSource::Canvas { canvas: other_canvas, revision: other_revision },
            ) => (canvas.id() == other_canvas.id() && revision == other_revision) || canvas.paints_alike(other_canvas),
            _ => false,
        }
    }
}

impl std::fmt::Debug for ImageSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageSource::Svg(svg) => write!(formatter, "Svg({:?})", svg.size()),
            ImageSource::Texture { id, size } => write!(formatter, "Texture({id:?}, {size:?})"),
            ImageSource::Asset { path, size } => write!(formatter, "Asset({path}, {size:?})"),
            ImageSource::Tiled { path, tile } => write!(formatter, "Tiled({path}, {tile:?})"),
            ImageSource::Canvas { canvas, revision } => write!(formatter, "Canvas({}, {revision})", canvas.id()),
        }
    }
}

/// RGBA, 8 bits a channel, sRGB. Straight alpha from the app, premultiplied in linear light from a render.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixmap {
    pub width: u32,
    pub height: u32,
    pub premultiplied: bool,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    pub max: u8,
    pub differing: usize,
}

fn decode(channel: u8) -> f32 {
    srgb_to_linear(channel as f32 / 255.0)
}

fn encode(channel: f32) -> u8 {
    (linear_to_srgb(channel.clamp(0.0, 1.0)) * 255.0).round() as u8
}

fn bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

impl Pixmap {
    pub fn new(width: u32, height: u32) -> Pixmap {
        Pixmap { width, height, premultiplied: true, data: vec![0; bytes(width, height)] }
    }

    pub fn picture(width: u32, height: u32, data: Vec<u8>) -> Pixmap {
        assert_eq!(data.len(), bytes(width, height), "picture data doesn't match its size");
        Pixmap { width, height, premultiplied: false, data }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        [self.data[at], self.data[at + 1], self.data[at + 2], self.data[at + 3]]
    }

    pub fn to_straight(&self) -> Pixmap {
        if !self.premultiplied {
            return self.clone();
        }
        let mut data = self.data.clone();
        for pixel in data.as_chunks_mut::<4>().0 {
            let alpha = pixel[3] as f32 / 255.0;
            if alpha > 0.0 && pixel[3] < 255 {
                for channel in &mut pixel[..3] {
                    *channel = encode(decode(*channel) / alpha);
                }
            }
        }
        Pixmap { premultiplied: false, data, ..*self }
    }

    pub fn to_premultiplied(&self) -> Pixmap {
        if self.premultiplied {
            return self.clone();
        }
        let mut data = self.data.clone();
        for pixel in data.as_chunks_mut::<4>().0 {
            let alpha = pixel[3] as f32 / 255.0;
            for channel in &mut pixel[..3] {
                *channel = encode(decode(*channel) * alpha);
            }
        }
        Pixmap { premultiplied: true, data, ..*self }
    }

    pub fn color(&self, x: u32, y: u32) -> Color {
        let straight = if self.premultiplied {
            let [red, green, blue, alpha] = self.pixel(x, y);
            let fraction = alpha as f32 / 255.0;
            if alpha == 0 {
                return Color::TRANSPARENT;
            }
            [red, green, blue].map(|channel| linear_to_srgb((decode(channel) / fraction).min(1.0)))
        } else {
            let [red, green, blue, _] = self.pixel(x, y);
            [red, green, blue].map(|channel| channel as f32 / 255.0)
        };
        Color::srgba(straight[0], straight[1], straight[2], self.pixel(x, y)[3] as f32 / 255.0)
    }

    /// Compared premultiplied in linear light, since sRGB magnifies differences in dark pixels.
    pub fn difference(&self, other: &Pixmap, tolerance: u8) -> Difference {
        assert_eq!((self.width, self.height), (other.width, other.height), "pixmaps differ in size");
        let (mine, theirs) = (self.to_premultiplied(), other.to_premultiplied());
        let mut difference = Difference { max: 0, differing: 0 };
        let light = |channel: usize, value: u8| if channel < 3 { decode(value) * 255.0 } else { value as f32 };
        for (first, second) in mine.data.as_chunks::<4>().0.iter().zip(theirs.data.as_chunks::<4>().0) {
            let worst = (0..4)
                .map(|channel| (light(channel, first[channel]) - light(channel, second[channel])).abs().round() as u8)
                .max()
                .unwrap_or(0);
            difference.max = difference.max.max(worst);
            if worst > tolerance {
                difference.differing += 1;
            }
        }
        difference
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        self.write_png(BufWriter::new(File::create(path)?))
    }

    pub fn encode_png(&self) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_png(&mut bytes)?;
        Ok(bytes)
    }

    /// Made smaller, if need be, to have no side longer than `longest`.
    pub fn fitted(&self, longest: u32) -> Cow<'_, Pixmap> {
        let side = self.width.max(self.height);
        if side <= longest {
            return Cow::Borrowed(self);
        }
        let shorter = |length: u32| ((u64::from(length) * u64::from(longest) / u64::from(side)) as u32).max(1);
        let (width, height) = (shorter(self.width), shorter(self.height));
        let from =
            |place: u32, length: u32, whole: u32| (u64::from(place) * u64::from(whole) / u64::from(length)) as u32;
        let mut data = Vec::with_capacity(bytes(width, height));
        for row in 0..height {
            for column in 0..width {
                data.extend(self.pixel(from(column, width, self.width), from(row, height, self.height)));
            }
        }
        Cow::Owned(Pixmap { width, height, premultiplied: self.premultiplied, data })
    }

    fn write_png(&self, sink: impl Write) -> std::io::Result<()> {
        let mut encoder = png::Encoder::new(sink, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
        writer.write_image_data(&self.to_straight().data).map_err(std::io::Error::other)
    }

    pub fn load_png(path: impl AsRef<Path>) -> std::io::Result<Pixmap> {
        Pixmap::decode_png(&std::fs::read(path)?)
    }

    pub fn decode_png(bytes: &[u8]) -> std::io::Result<Pixmap> {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(std::io::Error::other)?;
        // A few bytes can claim any size.
        if u64::from(reader.info().width) * u64::from(reader.info().height) > MOST_PIXELS {
            return Err(std::io::Error::other("the picture is too large"));
        }
        let mut data = vec![0; reader.output_buffer_size().unwrap_or(0)];
        let info = reader.next_frame(&mut data).map_err(std::io::Error::other)?;
        data.truncate(info.buffer_size());
        if info.color_type == png::ColorType::GrayscaleAlpha {
            data = data.as_chunks::<2>().0.iter().flat_map(|[gray, alpha]| [*gray, *gray, *gray, *alpha]).collect();
        }
        Ok(Pixmap::picture(info.width, info.height, data))
    }
}

const RASTER_LIMIT: usize = 16;
const MOST_PIXELS: u64 = 1 << 28;

/// About three seconds of work for each million pixels.
const MOST_LABOUR: f32 = 8.0;

/// How much its filters have to do for each pixel of the picture, where one octave of noise is 1. A few letters can ask
/// for hours of it.
fn labour(group: &usvg::Group, picture: usvg::Size) -> f32 {
    let scale = group.abs_transform().get_scale();
    let mut sum = 0.0;
    for filter in group.filters() {
        for part in filter.primitives() {
            let covered = part.rect().width() * scale.0 * part.rect().height() * scale.1;
            let share = (covered / (picture.width() * picture.height())).min(1.0);
            sum += share
                * match part.kind() {
                    Kind::Turbulence(noise) => noise.num_octaves() as f32,
                    Kind::ConvolveMatrix(convolved) => {
                        convolved.matrix().columns() as f32 * convolved.matrix().rows() as f32 * 0.05
                    }
                    Kind::Morphology(grown) => {
                        (grown.radius_x().get() * scale.0 * 2.0 + 1.0)
                            * (grown.radius_y().get() * scale.1 * 2.0 + 1.0)
                            * 0.05
                    }
                    _ => 0.1,
                };
        }
    }
    for node in group.children() {
        if let usvg::Node::Group(inner) = node {
            sum += labour(inner, picture);
        }
        node.subroots(|root| sum += labour(root, picture));
    }
    sum
}

static NEXT_SVG: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SvgError(String);

impl std::fmt::Display for SvgError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "the SVG can't be read: {}", self.0)
    }
}

impl std::error::Error for SvgError {}

pub struct Svg {
    id: u64,
    tree: usvg::Tree,
    rasters: Mutex<HashMap<(u32, u32), Arc<Pixmap>>>,
}

impl Svg {
    pub fn parse(data: &[u8]) -> Result<Svg, SvgError> {
        // The default resolver reads whatever files the SVG names.
        let image_href_resolver = usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        };
        let options = usvg::Options { image_href_resolver, ..usvg::Options::default() };
        let tree = usvg::Tree::from_data(data, &options).map_err(|why| SvgError(why.to_string()))?;
        if labour(tree.root(), tree.size()) > MOST_LABOUR {
            return Err(SvgError("its filters would take too long to draw".to_owned()));
        }
        Ok(Svg { id: NEXT_SVG.fetch_add(1, Ordering::Relaxed), tree, rasters: Mutex::default() })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn size(&self) -> Size {
        let size = self.tree.size();
        Size::new(size.width(), size.height())
    }

    pub fn raster(&self, width: u32, height: u32) -> Arc<Pixmap> {
        let mut rasters = self.rasters.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if rasters.len() >= RASTER_LIMIT && !rasters.contains_key(&(width, height)) {
            rasters.clear();
        }
        rasters
            .entry((width, height))
            .or_insert_with(|| {
                let Some(mut canvas) = tiny_skia::Pixmap::new(width.max(1), height.max(1)) else {
                    return Arc::new(Pixmap::picture(width, height, vec![0; bytes(width, height)]));
                };
                let size = self.size();
                let scale = (width as f32 / size.width).min(height as f32 / size.height);
                let left = (width as f32 - size.width * scale) * 0.5;
                let top = (height as f32 - size.height * scale) * 0.5;
                let transform = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, left, top);
                resvg::render(&self.tree, transform, &mut canvas.as_mut());
                let (raster_width, raster_height) = (canvas.width(), canvas.height());
                let mut data = canvas.take();
                // tiny-skia premultiplies in sRGB space; pictures are straight.
                for pixel in data.as_chunks_mut::<4>().0 {
                    let alpha = pixel[3] as u32;
                    if alpha > 0 && alpha < 255 {
                        for channel in &mut pixel[..3] {
                            *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
                        }
                    }
                }
                Arc::new(Pixmap::picture(raster_width, raster_height, data))
            })
            .clone()
    }
}

pub fn snap(rect: &Rect, scale: f32) -> (i32, i32, u32, u32) {
    let left = (rect.x * scale).round() as i32;
    let top = (rect.y * scale).round() as i32;
    let right = (rect.right() * scale).round() as i32;
    let bottom = (rect.bottom() * scale).round() as i32;
    (left, top, (right - left).max(0) as u32, (bottom - top).max(0) as u32)
}
