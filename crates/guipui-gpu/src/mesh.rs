//! A display list as triangles.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use guipui::element::TextContent;
use guipui::geometry::{Point, Rect};
use guipui::paint::canvas::Canvas;
use guipui::paint::display::{Affected, DrawCommand, Layered};
use guipui::paint::frost::Frost;
use guipui::paint::image::{ImageId, ImageSource, Pixmap, snap};
use guipui::paint::projection::{Projection, corners};
use guipui::paint::raster::{
    ATLAS_MARGIN, Lettering, PixelRect, Placing, at_detail, physical, picture_detail, shadow_area, shape_area,
};
use guipui::paint::stroke::Stroke;
use guipui::paint::{Blend, Border, Color, Corners, Gradient, srgb_to_linear};
use guipui::text::fonts::Fonts;

use crate::atlas::{Atlas, AtlasEntry};

/// What a renderer knows a texture by.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TextureKey {
    Texture(ImageId),
    Asset(Arc<str>),
    Tiled(Arc<str>),
    /// Its id, revision, and how often it was painted.
    Canvas(u64, u64, u64),
    /// A `Picture` that a host draws, at this size.
    Picture(u64, u32, u32),
    /// An SVG too large to share a texture, drawn at this size.
    Svg(u64, u32, u32),
}

impl TextureKey {
    /// Whether its pixels come with the batch that shows it.
    pub fn is_drawn(&self) -> bool {
        matches!(self, TextureKey::Canvas(..) | TextureKey::Svg(..))
    }
}

/// What to do about whatever the atlas has no room for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    Stop,
    LeaveOut,
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub affected: Box<Affected>,
    pub width: u32,
    pub height: u32,
    pub size: [f32; 2],
    pub scale: f32,
    pub corners: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub shown: [f32; 4],
    pub clip: [f32; 4],
    pub opacity: f32,
}

#[derive(Clone, Debug, Default)]
pub enum Step {
    #[default]
    Draw,
    Enter(Box<Layer>),
    Leave,
    /// What follows goes on a texture of its own, this large.
    Open {
        width: u32,
        height: u32,
        /// Whether it's the whole surface, drawn apart so that it can be read.
        whole: bool,
    },
    /// Ends that, and this batch puts it where it goes. The texture is its picture.
    Close(Blend),
    /// This batch puts what's been drawn, blurred, over itself. The blurred texture is its picture.
    Backdrop(Box<Frost>),
}

const LARGEST_LAYER: i32 = 8192;
const LAYER_STEP: u32 = 64;
const LARGE_SVG: u32 = 1024;
/// How far past what's in view a shader can still fetch colours from.
const BEYOND: i32 = 64;

#[derive(Default)]
pub struct Batch {
    pub step: Step,
    pub picture: Option<TextureKey>,
    pub pixels: Option<Arc<Pixmap>>,
    /// What has those, for sending only what was drawn since.
    pub canvas: Option<Canvas>,
    pub positions: Vec<[f32; 3]>,
    pub locals: Vec<[f32; 2]>,
    pub rects: Vec<[f32; 4]>,
    pub params: Vec<[f32; 4]>,
    pub fills: Vec<[f32; 4]>,
    pub borders: [Vec<[f32; 4]>; 4],
    pub uvs: Vec<[f32; 2]>,
    pub clips: Vec<[f32; 4]>,
    pub radii: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

pub type Packed = HashMap<Arc<str>, Arc<Pixmap>>;

#[derive(Debug)]
pub struct AtlasFull;

#[derive(Clone, Copy)]
struct Shape {
    tint: [f32; 4],
    cut: Option<(Rect, Corners)>,
}

struct Quad {
    area: Rect,
    rect: Rect,
    params: [f32; 4],
    fill: [f32; 4],
    borders: [[f32; 4]; 4],
    uv: [f32; 4],
    radii: [f32; 4],
}

struct Builder<'a> {
    scale: f32,
    fonts: &'a Fonts,
    atlas: &'a mut Atlas,
    packed: &'a Packed,
    placings: Vec<Placing>,
    layers: Vec<(i32, i32)>,
    /// Which pixels each texture being drawn on has.
    surfaces: Vec<PixelRect>,
    opened: Vec<(PixelRect, Layered)>,
    batches: Vec<Batch>,
}

pub fn build(
    commands: &[DrawCommand],
    (physical_width, physical_height): (u32, u32),
    scale: f32,
    fonts: &Fonts,
    atlas: &mut Atlas,
    packed: &Packed,
    overflow: Overflow,
) -> Result<Vec<Batch>, AtlasFull> {
    let full = PixelRect { left: 0, top: 0, right: physical_width as i32, bottom: physical_height as i32 };
    let mut builder = Builder {
        scale,
        fonts,
        atlas,
        packed,
        placings: vec![Placing::on(full)],
        layers: Vec::new(),
        surfaces: vec![full],
        opened: Vec::new(),
        batches: Vec::new(),
    };
    let apart = reads_surface(commands);
    if apart {
        let layered = Layered { area: full.rect(), shape: None, opacity: 1.0, blend: Blend::Normal };
        let (width, height) = layer_size(&full);
        builder.enter_layer(full, layered, Step::Open { width, height, whole: true });
    }
    for command in commands {
        match builder.command(command) {
            Err(AtlasFull) if overflow == Overflow::Stop => return Err(AtlasFull),
            _ => {}
        }
    }
    if apart {
        builder.close();
    }
    Ok(builder.batches)
}

/// A window's own surface can't be read, as blurring what's behind something needs.
fn reads_surface(commands: &[DrawCommand]) -> bool {
    let mut depth = 0;
    commands.iter().any(|command| {
        match command {
            DrawCommand::PushEffect(_) | DrawCommand::PushLayer(_) => depth += 1,
            DrawCommand::PopEffect | DrawCommand::PopLayer => depth -= 1,
            _ => {}
        }
        depth == 0 && matches!(command, DrawCommand::Backdrop { .. })
    })
}

/// A little larger than it must be, so that a layer changing size can mostly keep its texture.
fn layer_size(area: &PixelRect) -> (u32, u32) {
    let side = |from: i32, to: i32| ((to - from).max(1) as u32).next_multiple_of(LAYER_STEP).min(LARGEST_LAYER as u32);
    (side(area.left, area.right), side(area.top, area.bottom))
}

fn linear_tint(color: Color, opacity: f32) -> [f32; 4] {
    [srgb_to_linear(color.red), srgb_to_linear(color.green), srgb_to_linear(color.blue), color.alpha * opacity]
}

fn shifted([x, y, far]: [f32; 3], (left, top): (i32, i32)) -> [f32; 3] {
    [x - left as f32 * far, y - top as f32 * far, far]
}

fn clip_from(clip: PixelRect, (left, top): (i32, i32)) -> [f32; 4] {
    [clip.left - left, clip.top - top, clip.right - left, clip.bottom - top].map(|edge| edge as f32)
}

fn lay(batch: &mut Batch, placing: &Placing, origin: (i32, i32), quad: &Quad, area: Rect) {
    let clip = clip_from(placing.clip, origin);
    let uv_at = |corner: Point| {
        let whole = quad.area;
        let (across, down) = ((corner.x - whole.x) / whole.width, (corner.y - whole.y) / whole.height);
        let [left, top, right, bottom] = quad.uv;
        [left + (right - left) * across, top + (bottom - top) * down]
    };
    let first = batch.positions.len() as u32;
    for corner in corners(&area) {
        batch.positions.push(shifted(placing.transform.place(corner), origin));
        batch.locals.push([corner.x, corner.y]);
        batch.rects.push([quad.rect.x, quad.rect.y, quad.rect.width, quad.rect.height]);
        batch.params.push(quad.params);
        batch.fills.push(quad.fill);
        for (side, color) in batch.borders.iter_mut().zip(quad.borders) {
            side.push(color);
        }
        batch.uvs.push(uv_at(corner));
        batch.clips.push(clip);
        batch.radii.push(quad.radii);
    }
    batch.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
}

impl Builder<'_> {
    fn placing(&self) -> Placing {
        *self.placings.last().expect("the surface's own is never popped")
    }

    fn command(&mut self, command: &DrawCommand) -> Result<(), AtlasFull> {
        match command {
            DrawCommand::Rect { rect, fill, radius, border } => self.rect(rect, *fill, None, radius, *border),
            DrawCommand::Gradient { rect, gradient, radius } => {
                self.rect(rect, gradient.from, Some(*gradient), radius, None)
            }
            DrawCommand::Text { rect, content, color, part } => self.text(rect, content, *color, part.as_ref())?,
            DrawCommand::Image { rect, source, radius } => self.image(rect, source, radius)?,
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
            DrawCommand::PushEffect(affected) => self.enter(affected),
            DrawCommand::PopEffect => self.leave(),
            DrawCommand::Backdrop { rect, radius, blur, opacity } => self.backdrop(rect, radius, *blur, *opacity),
            DrawCommand::PushLayer(layered) => self.open(layered),
            DrawCommand::PopLayer => self.close(),
        }
        Ok(())
    }

    fn enter(&mut self, affected: &Affected) {
        let scale = self.scale;
        let Placing { clip, within, transform, opacity, .. } = self.placing();
        let own = PixelRect::from_rect(&affected.rect, scale);
        let grown = |rect: PixelRect, by: i32| PixelRect {
            left: rect.left - by,
            top: rect.top - by,
            right: rect.right + by,
            bottom: rect.bottom + by,
        };
        let mut area = grown(own, (affected.effect.reach.max(0.0) * scale).ceil() as i32);
        let (left, top) = self.layers.last().copied().unwrap_or_default();
        if within.is_none() && transform == Projection::translate(Point::new(-left as f32, -top as f32)) {
            let seen = PixelRect {
                left: clip.left + left,
                top: clip.top + top,
                right: clip.right + left,
                bottom: clip.bottom + top,
            };
            area = area.intersect(&grown(seen, BEYOND));
        }
        if let Some(within) = within {
            area = area.intersect(&PixelRect::from_rect(&within, 1.0));
        }
        let width = (area.right - area.left).clamp(1, LARGEST_LAYER);
        let height = (area.bottom - area.top).clamp(1, LARGEST_LAYER);
        let (wide, tall) = (width as f32, height as f32);
        let size = [affected.rect.width * scale, affected.rect.height * scale];
        let corner = Point::new(affected.rect.x * scale, affected.rect.y * scale);
        let place = |across: i32, down: i32| {
            let at = Point::new((area.left + across) as f32, (area.top + down) as f32);
            let uv = [(at.x - corner.x) / size[0].max(1.0), (at.y - corner.y) / size[1].max(1.0)];
            (transform.place(at), uv)
        };
        let (from_left, from_top) = self.origin();
        let places = [place(0, 0), place(width, 0), place(width, height), place(0, height)];
        let layer = Layer {
            affected: Box::new(affected.clone()),
            width: width as u32,
            height: height as u32,
            size,
            scale,
            corners: places.map(|(corner, _)| shifted(corner, (from_left, from_top))),
            uvs: places.map(|(_, uv)| uv),
            shown: [
                (corner.x - area.left as f32) / wide,
                (corner.y - area.top as f32) / tall,
                size[0] / wide,
                size[1] / tall,
            ],
            clip: clip_from(clip, (from_left, from_top)),
            opacity,
        };
        self.batches.push(Batch { step: Step::Enter(Box::new(layer)), ..Batch::default() });
        self.layers.push((area.left, area.top));
        self.surfaces.push(PixelRect { left: 0, top: 0, right: width, bottom: height });
        let transform = Projection::translate(Point::new(-area.left as f32, -area.top as f32));
        let whole = PixelRect { left: 0, top: 0, right: width, bottom: height };
        self.placings.push(Placing { transform, ..Placing::on(whole) });
    }

    fn leave(&mut self) {
        if self.layers.pop().is_none() {
            return;
        }
        self.placings.pop();
        self.surfaces.pop();
        self.batches.push(Batch { step: Step::Leave, ..Batch::default() });
    }

    fn origin(&self) -> (i32, i32) {
        self.surfaces.last().map_or((0, 0), |surface| (surface.left, surface.top))
    }

    fn open(&mut self, layered: &Layered) {
        let area = self.placing().reached(&layered.area, self.scale);
        let (width, height) = layer_size(&area);
        self.enter_layer(area, layered.clone(), Step::Open { width, height, whole: false });
    }

    fn enter_layer(&mut self, area: PixelRect, layered: Layered, step: Step) {
        self.batches.push(Batch { step, ..Batch::default() });
        self.opened.push((area, layered));
        self.surfaces.push(area);
        self.placings.push(Placing { clip: area, opacity: 1.0, ..self.placing() });
    }

    fn close(&mut self) {
        let Some((area, layered)) = self.opened.pop() else { return };
        self.placings.pop();
        self.surfaces.pop();
        let placing = self.placing();
        let (origin, scale) = (self.origin(), self.scale);
        let whole = area.rect();
        let (width, height) = layer_size(&area);
        let (rect, corners, transform) = match &layered.shape {
            Some((shape, corners)) => (physical(shape, scale), corners.scaled(scale), placing.transform),
            None => (whole, Corners::ZERO, Projection::IDENTITY),
        };
        let shaped = f32::from(u8::from(layered.shape.is_some()));
        let quad = Quad {
            area: if layered.shape.is_some() { shape_area(&rect, transform.least_stretch(&rect)) } else { rect },
            rect,
            params: [0.0, shaped, 5.0, transform.even_stretch().unwrap_or(0.0)],
            fill: [placing.opacity * layered.opacity; 4],
            borders: [
                [whole.x - origin.0 as f32, whole.y - origin.1 as f32, width as f32, height as f32],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
            ],
            uv: [0.0; 4],
            radii: corners.array(),
        };
        let mut batch = Batch { step: Step::Close(layered.blend), ..Batch::default() };
        if area.left < area.right && area.top < area.bottom && transform != Projection::NOWHERE {
            lay(&mut batch, &Placing { clip: area, transform, ..Placing::on(area) }, origin, &quad, quad.area);
        }
        self.batches.push(batch);
    }

    fn backdrop(&mut self, rect: &Rect, radius: &Corners, blur: f32, opacity: f32) {
        let placing = self.placing();
        let transform = placing.transform;
        let area = placing.reached(rect, self.scale);
        let Some(surface) = self.surfaces.last() else { return };
        let Some(frost) = Frost::new(&area, surface, blur * self.scale) else { return };
        let rect = physical(rect, self.scale);
        let quad = Quad {
            area: shape_area(&rect, transform.least_stretch(&rect)),
            rect,
            params: [0.0, 1.0, 5.0, transform.even_stretch().unwrap_or(0.0)],
            fill: [placing.opacity * opacity; 4],
            borders: [
                [
                    frost.from[0] as f32,
                    frost.from[1] as f32,
                    (frost.width as i32 * frost.step) as f32,
                    (frost.height as i32 * frost.step) as f32,
                ],
                [0.0; 4],
                [0.0; 4],
                [0.0; 4],
            ],
            uv: [0.0; 4],
            radii: radius.scaled(self.scale).array(),
        };
        let cut = placing.cut(quad.area);
        if cut.is_empty() || transform == Projection::NOWHERE {
            return;
        }
        let mut batch = Batch { step: Step::Backdrop(Box::new(frost)), ..Batch::default() };
        lay(&mut batch, &placing, self.origin(), &quad, cut);
        self.batches.push(batch);
    }

    fn batch(&mut self, picture: Option<TextureKey>) -> &mut Batch {
        let goes_on = |batch: &Batch| matches!(batch.step, Step::Draw) && batch.picture == picture;
        if !self.batches.last().is_some_and(goes_on) {
            self.batches.push(Batch { picture, ..Batch::default() });
        }
        self.batches.last_mut().expect("just pushed")
    }

    fn push(&mut self, picture: Option<TextureKey>, quad: Quad) {
        let placing = self.placing();
        let Placing { clip, transform, .. } = placing;
        let area = placing.cut(quad.area);
        let hidden = clip.left >= clip.right || clip.top >= clip.bottom || transform == Projection::NOWHERE;
        if hidden || area.is_empty() {
            return;
        }
        let origin = self.origin();
        lay(self.batch(picture), &placing, origin, &quad, area);
    }

    fn rect(&mut self, rect: &Rect, fill: Color, gradient: Option<Gradient>, radius: &Corners, border: Option<Border>) {
        let scale = self.scale;
        let Placing { transform, opacity, .. } = self.placing();
        let stretch = transform.even_stretch().unwrap_or(0.0);
        let local = Rect::new(rect.x * scale, rect.y * scale, rect.width * scale, rect.height * scale);
        let fade = |color: Color| color.linear_premultiplied().map(|channel| channel * opacity);
        let (border_width, borders) = match border {
            Some(border) => {
                let colors = border.colors;
                (border.width * scale, [fade(colors.top), fade(colors.right), fade(colors.bottom), fade(colors.left)])
            }
            None => (0.0, [[0.0; 4]; 4]),
        };
        let quad = Quad {
            area: shape_area(&local, transform.least_stretch(&local)),
            rect: local,
            // A gradient has no border, so it uses the border's colour and width for its end and angle.
            params: match gradient {
                Some(gradient) => [0.0, gradient.angle, 4.0, stretch],
                None => [0.0, border_width, 0.0, stretch],
            },
            radii: radius.scaled(scale).array(),
            fill: fade(fill),
            borders: match gradient {
                Some(gradient) => [fade(gradient.to), [0.0; 4], [0.0; 4], [0.0; 4]],
                None => borders,
            },
            uv: [0.0; 4],
        };
        self.push(None, quad);
    }

    fn shadow(&mut self, rect: &Rect, color: Color, radius: &Corners, blur: f32) {
        let scale = self.scale;
        let Placing { transform, opacity, .. } = self.placing();
        let stretch = transform.even_stretch().unwrap_or(0.0);
        let local = Rect::new(rect.x * scale, rect.y * scale, rect.width * scale, rect.height * scale);
        let quad = Quad {
            area: shadow_area(&local, blur * scale, transform.least_stretch(&local)),
            rect: local,
            params: [0.0, blur * scale, 3.0, stretch],
            radii: radius.scaled(scale).array(),
            fill: color.linear_premultiplied().map(|channel| channel * opacity),
            borders: [[0.0; 4]; 4],
            uv: [0.0; 4],
        };
        self.push(None, quad);
    }

    fn stroke(&mut self, corner: Point, stroke: &Stroke) {
        let (scale, placing, origin) = (self.scale, self.placing(), self.origin());
        let Placing { clip, within, transform, opacity, .. } = placing;
        let Some(bounds) = stroke.bounds() else { return };
        let bounds = physical(&bounds.translate(corner), scale);
        let stretch = transform.least_stretch(&bounds);
        let seen = placing.cut(shape_area(&bounds, stretch));
        let shown = transform.bounds(&seen).is_none_or(|shown| !shown.intersect(&clip.rect()).is_empty());
        if seen.is_empty() || !shown || transform == Projection::NOWHERE {
            return;
        }
        let faint = opacity * stroke.faintness(scale, stretch);
        let fill = stroke.color.linear_premultiplied().map(|channel| channel * faint);
        let even = transform.even_stretch().unwrap_or(0.0);
        let clip = clip_from(clip, origin);
        // The rest of the rectangle has what's cut away inside a transform.
        let kept = within.map_or([f32::MIN, f32::MIN, f32::MAX, f32::MAX], |within| {
            [within.x, within.y, within.right(), within.bottom()]
        });
        let ribbons = stroke.ribbons(corner, scale, stretch);
        let batch = self.batch(None);
        for ribbon in &ribbons {
            for piece in &ribbon.pieces {
                let first = batch.positions.len() as u32;
                for corner in piece.corners {
                    batch.positions.push(shifted(transform.place(corner), origin));
                    batch.locals.push(piece.place(corner));
                    batch.rects.push([corner.x, corner.y, 0.0, 0.0]);
                    batch.params.push([ribbon.length, ribbon.half, 6.0, even]);
                    batch.fills.push(fill);
                    batch.borders.iter_mut().for_each(|side| side.push(kept));
                    batch.uvs.push([0.0; 2]);
                    batch.clips.push(clip);
                    batch.radii.push([0.0; 4]);
                }
                batch.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
            }
        }
    }

    fn textured(&mut self, picture: Option<TextureKey>, local: Rect, uv: [f32; 4], tint: [f32; 4]) {
        self.cut_textured(picture, local, uv, tint, None);
    }

    fn cut_textured(
        &mut self,
        picture: Option<TextureKey>,
        local: Rect,
        uv: [f32; 4],
        tint: [f32; 4],
        shape: Option<(Rect, Corners)>,
    ) {
        let stretch = self.placing().transform.even_stretch().unwrap_or(0.0);
        let (rect, radii) = shape.map_or((local, [0.0; 4]), |(rect, corners)| (rect, corners.array()));
        let mode = if picture.is_some() { 2.0 } else { 1.0 };
        let multiplied = if matches!(picture, Some(TextureKey::Picture(..))) { 1.0 } else { 0.0 };
        let quad = Quad {
            area: local,
            rect,
            params: [0.0, multiplied, mode, stretch],
            fill: tint,
            borders: [[0.0; 4]; 4],
            uv,
            radii,
        };
        self.push(picture, quad);
    }

    fn atlas_quad(&self, local: Rect, entry: AtlasEntry, detail: f32) -> (Rect, [f32; 4]) {
        let size = self.atlas.size as f32;
        let margin = ATLAS_MARGIN;
        let room = margin / detail;
        let area = Rect::new(local.x - room, local.y - room, local.width + room * 2.0, local.height + room * 2.0);
        let (left, top) = (entry.x as f32 - margin, entry.y as f32 - margin);
        let (right, bottom) = ((entry.x + entry.width) as f32 + margin, (entry.y + entry.height) as f32 + margin);
        (area, [left / size, top / size, right / size, bottom / size])
    }

    fn text(
        &mut self,
        rect: &Rect,
        content: &TextContent,
        color: Color,
        part: Option<&Range<usize>>,
    ) -> Result<(), AtlasFull> {
        let Placing { clip, transform, opacity, .. } = self.placing();
        let seen = transform.is_identity().then(|| clip.rect());
        let cut = clip.rect();
        let near = Rect::new(cut.x - 2.0, cut.y - 2.0, cut.width + 4.0, cut.height + 4.0);
        let lettering = Lettering::new(&self.placing(), rect, content, self.scale);
        let detail = lettering.detail;
        let placed = self.fonts.place(content, rect.width, lettering.origin(rect), self.scale * detail, seen, part);
        for (rect, fill) in &placed.behind {
            self.rect(&lettering.beside(rect), *fill, None, &Corners::ZERO, None);
        }
        for glyph in placed.glyphs {
            let color = glyph.color.unwrap_or(color);
            let mask = &glyph.mask;
            let width = mask.width;
            let texel = |column: u32, row: u32| {
                let at = (row * width + column) as usize;
                if mask.color {
                    let pixel = &mask.data[at * 4..at * 4 + 4];
                    [pixel[0], pixel[1], pixel[2], pixel[3]]
                } else {
                    [255, 255, 255, mask.data[at]]
                }
            };
            let local = lettering.letter(glyph.x, glyph.y, mask.width, mask.height);
            // Out of view they would only fill the atlas, which has a size.
            if seen.is_none() && transform.bounds(&local).is_some_and(|shown| !shown.intersects(&near)) {
                continue;
            }
            let entry = self.atlas.entry(&glyph.mask, mask.width, mask.height, texel).ok_or(AtlasFull)?;
            let tint = if mask.color { [1.0, 1.0, 1.0, color.alpha * opacity] } else { linear_tint(color, opacity) };
            let (area, uv) = self.atlas_quad(local, entry, detail);
            self.textured(None, area, uv, tint);
        }
        for (rect, fill) in &placed.over {
            self.rect(&lettering.beside(rect), fill.unwrap_or(color), None, &Corners::ZERO, None);
        }
        Ok(())
    }

    fn drawn(&mut self, picture: TextureKey, pixels: Arc<Pixmap>, local: Rect, shape: Shape) {
        let picture = Some(picture);
        self.cut_textured(picture.clone(), local, [0.0, 0.0, 1.0, 1.0], shape.tint, shape.cut);
        if let Some(batch) = self.batches.last_mut().filter(|batch| batch.picture == picture) {
            batch.pixels = Some(pixels);
        }
    }

    fn image(&mut self, rect: &Rect, source: &ImageSource, radius: &Corners) -> Result<(), AtlasFull> {
        let (left, top, width, height) = snap(rect, self.scale);
        if width == 0 || height == 0 {
            return Ok(());
        }
        let Placing { opacity, .. } = self.placing();
        let detail = picture_detail(&self.placing(), rect, (width, height), self.scale);
        let [wide, tall] = [width, height].map(|side| at_detail(side, detail));
        let local = Rect::new(left as f32, top as f32, width as f32, height as f32);
        let tint = [1.0, 1.0, 1.0, opacity];
        let cut = (*radius != Corners::ZERO).then(|| (local, radius.scaled(self.scale)));
        let shape = Shape { tint, cut };
        match source {
            ImageSource::Svg(svg) => {
                if wide.max(tall) > LARGE_SVG {
                    let fits = (LARGEST_LAYER as f32 / wide.max(tall) as f32).min(1.0);
                    let [across, down] = [wide, tall].map(|side| ((side as f32 * fits) as u32).max(1));
                    self.drawn(TextureKey::Svg(svg.id(), across, down), svg.raster(across, down), local, shape);
                    return Ok(());
                }
                let raster = svg.raster(wide, tall);
                let entry = self
                    .atlas
                    .entry(&raster, raster.width, raster.height, |column, row| raster.pixel(column, row))
                    .ok_or(AtlasFull)?;
                let (area, uv) = self.atlas_quad(local, entry, detail);
                self.cut_textured(None, area, uv, tint, cut);
            }
            ImageSource::Texture { id, .. } => {
                self.cut_textured(Some(TextureKey::Texture(*id)), local, [0.0, 0.0, 1.0, 1.0], tint, cut)
            }
            ImageSource::Picture { picture: shown, .. } => {
                if let Some(canvas) = Canvas::of(shown) {
                    // It may have been drawn on since the interface was made, as by a scene in the same frame.
                    let revision = canvas.revision();
                    let pixels = canvas.shown(wide, tall, self.scale * detail);
                    let picture = TextureKey::Canvas(canvas.id(), revision, canvas.paints());
                    self.drawn(picture.clone(), pixels, local, shape);
                    if let Some(batch) = self.batches.last_mut().filter(|batch| batch.picture == Some(picture)) {
                        batch.canvas = Some(canvas);
                    }
                    return Ok(());
                }
                let (width, height) = shown.pixels().unwrap_or((width, height));
                let picture = TextureKey::Picture(shown.id(), width, height);
                self.cut_textured(Some(picture), local, [0.0, 0.0, 1.0, 1.0], tint, cut)
            }
            ImageSource::Asset { path, .. } => match self.packed.get(path) {
                Some(picture) => {
                    let texel = |column, row| picture.pixel(column, row);
                    let entry =
                        self.atlas.entry_clamped(picture, picture.width, picture.height, texel).ok_or(AtlasFull)?;
                    let size = self.atlas.size as f32;
                    let (right, bottom) = ((entry.x + entry.width) as f32, (entry.y + entry.height) as f32);
                    let uv = [entry.x as f32 / size, entry.y as f32 / size, right / size, bottom / size];
                    self.cut_textured(None, local, uv, tint, cut);
                }
                None => {
                    self.cut_textured(Some(TextureKey::Asset(path.clone())), local, [0.0, 0.0, 1.0, 1.0], tint, cut)
                }
            },
            ImageSource::Tiled { path, tile } => {
                let repeats =
                    [0.0, 0.0, width as f32 / (tile.width * self.scale), height as f32 / (tile.height * self.scale)];
                self.cut_textured(Some(TextureKey::Tiled(path.clone())), local, repeats, tint, cut)
            }
        }
        Ok(())
    }
}
