//! `Fonts`, which finds, measures and draws letters.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard};

use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, CacheKeyFlags, Family, FeatureTag, FontFeatures, FontSystem, LayoutGlyph, Metrics,
    Shaping, Style, SwashCache, SwashContent, Weight, fontdb,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::element::{Features, TextContent, Truncate};
use crate::geometry::{Point, Rect, Size};
use crate::paint::Color;
use crate::style::TextAlign;
#[cfg(target_vendor = "apple")]
use crate::text::apple;
use crate::text::line::{Letter, TextLine};
#[cfg(any(target_os = "ios", target_os = "android"))]
use crate::text::phone;
use crate::text::recent::{Kept, LONG, Recent};
use crate::text::rich::{Shaping as SpanShaping, Spans, TextSpan};
use crate::text::{TextMeasure, paragraphs};

pub const LINE_SPACING: f32 = 1.2;

const WRAP_SLACK: f32 = 0.5;

const MEASURE_CACHE_LIMIT: usize = 16_384;
const SHAPED_CACHE_LIMIT: usize = 4_096;
const SHAPED_GLYPHS_LIMIT: usize = 250_000;
const BLOCKS_LIMIT: usize = 250_000;
const MASK_CACHE_LIMIT: usize = 16_384;

pub struct GlyphMask {
    pub width: u32,
    pub height: u32,
    pub color: bool,
    pub data: Vec<u8>,
}

pub struct PlacedGlyph {
    pub x: i32,
    pub y: i32,
    pub mask: Arc<GlyphMask>,
    pub color: Option<Color>,
}

/// Everything drawn for some text, in the order it goes down: what's behind the letters, them, and what's over them.
#[derive(Default)]
pub struct PlacedText {
    pub behind: Vec<(Rect, Color)>,
    pub glyphs: Vec<PlacedGlyph>,
    /// Underlines and the like. With no colour of its own, one is the colour of the text.
    pub over: Vec<(Rect, Option<Color>)>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct MeasureKey {
    text: Arc<str>,
    size: u32,
    font: Option<Arc<str>>,
    width: u32,
    truncate: Truncate,
    weight: u16,
    line_height: Option<u32>,
    paragraph_space: u32,
    features: Features,
    shaping: Option<Arc<[SpanShaping]>>,
}

/// One line of a paragraph, with everything about it counted from where the paragraph starts.
struct BlockLine {
    glyphs: Range<usize>,
    line: TextLine,
    /// How much further it is to the next line than the letters are tall.
    leading: f32,
}

/// A paragraph laid out. An edit makes only the one it's in afresh.
struct Block {
    glyphs: Vec<LayoutGlyph>,
    lines: Vec<BlockLine>,
    width: f32,
    height: f32,
}

struct ShapedLine {
    block: Arc<Block>,
    glyphs: Range<usize>,
    /// Where its paragraph starts in the whole text, which the glyphs count from.
    start: usize,
    baseline: f32,
}

struct Shaped {
    shaped: Vec<ShapedLine>,
    lines: Arc<[TextLine]>,
}

/// What was cut from a text to make it fit: the bytes between the two.
type Cut = Option<Range<usize>>;

struct Inner {
    system: FontSystem,
    hinting: bool,
    revision: u64,
    swash: SwashCache,
    measured: Recent<MeasureKey, Size>,
    fitted: Recent<MeasureKey, Cut>,
    shaped: Recent<(MeasureKey, TextAlign), Arc<Shaped>>,
    shaped_glyphs: usize,
    blocks: Kept<(MeasureKey, TextAlign), Arc<Block>>,
    told: bool,
    masks: HashMap<CacheKey, Option<(i32, i32, Arc<GlyphMask>)>>,
}

impl Inner {
    fn forget(&mut self) {
        self.revision += 1;
        self.measured.clear();
        self.fitted.clear();
        self.shaped.clear();
        self.shaped_glyphs = 0;
        self.blocks.clear();
    }
}

fn measure_key(content: &TextContent, width: f32) -> MeasureKey {
    MeasureKey {
        text: content.text.clone(),
        size: content.size.to_bits(),
        font: content.font.clone(),
        width: width.to_bits(),
        truncate: content.truncate,
        weight: content.weight,
        line_height: content.line_height.map(f32::to_bits),
        paragraph_space: content.paragraph_space.to_bits(),
        features: content.features.clone(),
        shaping: content.spans.as_ref().and_then(Spans::shaping).cloned(),
    }
}

/// A variable font is listed at one weight only, and cosmic-text leaves the family for any font with the exact weight
/// asked for. So each weight a family lacks is listed too, as its nearest face.
fn fill_weights(database: &mut fontdb::Database, family: &str) {
    for style in [fontdb::Style::Normal, fontdb::Style::Italic] {
        let faces: Vec<fontdb::FaceInfo> = database
            .faces()
            .filter(|face| face.style == style && face.stretch == fontdb::Stretch::Normal)
            .filter(|face| face.families.iter().any(|(name, _)| name == family))
            .cloned()
            .collect();
        for weight in (100..=900).step_by(100) {
            let nearest = faces.iter().min_by_key(|face| face.weight.0.abs_diff(weight));
            if let Some(face) = nearest.filter(|face| face.weight.0 != weight) {
                database.push_face_info(fontdb::FaceInfo { weight: fontdb::Weight(weight), ..face.clone() });
            }
        }
    }
}

#[derive(Clone)]
pub struct Fonts {
    inner: Arc<Mutex<Inner>>,
}

impl Default for Fonts {
    fn default() -> Fonts {
        Fonts::new()
    }
}

/// The shaper panics on a size of nothing, and never finishes with one below it.
fn metrics(size: f32, spacing: f32) -> Metrics {
    let size = if size.is_finite() { size.max(STAND_IN_SIZE) } else { STAND_IN_SIZE };
    Metrics::new(size, size * spacing)
}

/// How far it is from line to line, as so many times the size of the letters.
fn spacing(content: &TextContent) -> f32 {
    content.line_height.filter(|height| height.is_finite()).map_or(LINE_SPACING, |height| height.max(TIGHTEST))
}

/// The library knows nothing of elements among the words, so each is a letter too small to see with room after it. A
/// line can break on either side of this one, and any font has it.
const STAND_IN: &str = "\u{2014}";
const STAND_IN_SIZE: f32 = 0.01;
const TIGHTEST: f32 = 0.1;
const IS_ROOM: usize = 1;

fn features(content: &TextContent) -> FontFeatures {
    let mut features = FontFeatures::new();
    for (name, value) in content.features.iter() {
        features.set(FeatureTag::new(&name), value);
    }
    features
}

fn attributes<'a>(content: &'a TextContent, shaping: Option<&'a SpanShaping>, hinting: bool) -> Attrs<'a> {
    let font = shaping.and_then(|shaping| shaping.font.as_ref()).or(content.font.as_ref());
    let attrs = match font {
        Some(family) => Attrs::new().family(Family::Name(family)),
        None => Attrs::new(),
    }
    .weight(Weight(shaping.and_then(|shaping| shaping.weight).unwrap_or(content.weight)))
    .font_features(features(content))
    .cache_key_flags(if hinting { CacheKeyFlags::empty() } else { CacheKeyFlags::DISABLE_HINTING });
    let Some(shaping) = shaping else { return attrs };
    let attrs = if shaping.italic == Some(true) { attrs.style(Style::Italic) } else { attrs };
    match shaping.room() {
        Some(room) => attrs
            .metadata(IS_ROOM)
            .metrics(Metrics::new(STAND_IN_SIZE, room.height * LINE_SPACING))
            .letter_spacing(room.width / STAND_IN_SIZE),
        None => attrs.metrics(metrics(shaping.size().unwrap_or(content.size), spacing(content))),
    }
}

/// The text engine panics without a font, so with none everything's shown as nothing.
fn has_none(inner: &mut Inner) -> bool {
    let none = inner.system.db().is_empty();
    if none && !std::mem::replace(&mut inner.told, true) {
        log::error!("there are no fonts, so no text shows. Load one with `Fonts::load` or `Window::fonts`.");
    }
    none
}

/// Lays out one paragraph, which is `part` of the text.
fn buffer(inner: &mut Inner, content: &TextContent, part: &Range<usize>, max_width: f32) -> Buffer {
    let text = if has_none(inner) { "" } else { &content.text[part.clone()] };
    let Inner { system, hinting, .. } = inner;
    let hinting = *hinting;
    let size = metrics(content.size, spacing(content));
    let mut buffer = Buffer::new(system, size);
    // A box snapped to pixels can be a hair narrower than its text measured.
    buffer.set_size(system, max_width.is_finite().then_some(max_width + WRAP_SLACK), None);
    let align = match content.align {
        TextAlign::Start => None,
        TextAlign::Center => Some(Align::Center),
        TextAlign::End => Some(Align::End),
    };
    let plain = attributes(content, None, hinting);
    let shaping = content.spans.as_ref().and_then(Spans::shaping).map_or(&[][..], |shaping| shaped_in(shaping, part));
    if shaping.is_empty() {
        buffer.set_text(system, text, &plain, Shaping::Advanced, align);
    } else {
        // A line is only as tall as what says how tall it is.
        let plain = plain.metrics(size);
        let whole = |at: usize| text.floor_char_boundary(at.saturating_sub(part.start).min(text.len()));
        let (mut parts, mut done) = (Vec::with_capacity(shaping.len() * 2 + 1), 0);
        for shaping in shaping {
            let (from, to) = (whole(shaping.part.start).max(done), whole(shaping.part.end));
            if to <= from {
                continue;
            }
            parts.push((&text[done..from], plain.clone()));
            let shown = if shaping.room().is_some() { STAND_IN } else { &text[from..to] };
            parts.push((shown, attributes(content, Some(shaping), hinting)));
            done = to;
        }
        parts.push((&text[done..], plain.clone()));
        parts.retain(|(part, _)| !part.is_empty());
        buffer.set_rich_text(system, parts, &plain, Shaping::Advanced, align);
    }
    buffer.shape_until_scroll(system, false);
    buffer
}

/// Those that touch `part`, of what's in order.
fn shaped_in<'shaping>(shaping: &'shaping [SpanShaping], part: &Range<usize>) -> &'shaping [SpanShaping] {
    let first = shaping.partition_point(|shaping| shaping.part.end <= part.start);
    let last = shaping.partition_point(|shaping| shaping.part.start < part.end);
    &shaping[first..last.max(first)]
}

fn block(inner: &mut Inner, content: &TextContent, part: &Range<usize>, width: f32) -> Block {
    let buffer = buffer(inner, content, part, width);
    let (text, spacing) = (&content.text[part.clone()], spacing(content));
    let mut block = Block { glyphs: Vec::new(), lines: Vec::new(), width: 0.0, height: 0.0 };
    for run in buffer.layout_runs() {
        let tall = |glyph: &LayoutGlyph| match (glyph.metadata, glyph.line_height_opt) {
            (IS_ROOM, Some(height)) => height / LINE_SPACING,
            (_, Some(height)) => height / spacing,
            (_, None) => content.size,
        };
        let height = run.glyphs.iter().map(tall).reduce(f32::max).unwrap_or(content.size);
        // One can be left with nothing on it where it's too narrow for a letter.
        let before = block.lines.last().map_or(0, |line| line.line.part.end);
        let first = run.glyphs.iter().map(|glyph| glyph.start).min().unwrap_or(before);
        let last = run.glyphs.iter().map(|glyph| glyph.end).max().unwrap_or(before);
        let empty_at = match (content.align, width.is_finite()) {
            (TextAlign::Center, true) => width * 0.5,
            (TextAlign::End, true) => width,
            _ => 0.0,
        };
        let line = TextLine {
            part: first..last,
            top: run.line_top,
            height,
            baseline: run.line_y,
            letters: letters(text, run.glyphs, content.size),
            leftward: run.rtl,
            empty_at,
        };
        let glyphs = block.glyphs.len()..block.glyphs.len() + run.glyphs.len();
        block.lines.push(BlockLine { glyphs, line, leading: run.line_height - height });
        block.glyphs.extend_from_slice(run.glyphs);
        block.width = block.width.max(run.line_w);
        block.height += run.line_height;
    }
    if block.lines.is_empty() {
        let size = content.size;
        let line = TextLine {
            part: 0..0,
            top: 0.0,
            height: size,
            baseline: size * (0.8 + (spacing - 1.0) * 0.5),
            letters: Vec::new(),
            leftward: false,
            empty_at: 0.0,
        };
        block.lines.push(BlockLine { glyphs: 0..0, line, leading: size * (spacing - 1.0) });
        block.height = size * spacing;
    }
    block
}

/// Each paragraph, and where it starts.
fn blocks(inner: &mut Inner, content: &TextContent, width: f32) -> Vec<(usize, Arc<Block>)> {
    let parts = paragraphs(&content.text);
    if let [part] = &parts[..] {
        return vec![(part.start, Arc::new(block(inner, content, part, width)))];
    }
    let most = BLOCKS_LIMIT.max(content.text.len() * 2);
    let kept = |part: Range<usize>| {
        let text = &content.text[part.clone()];
        let shaping = content.spans.as_ref().and_then(Spans::shaping).map(|shaping| shaped_in(shaping, &part));
        let shaping = shaping.filter(|shaping| !shaping.is_empty());
        let own = |shaping: &[SpanShaping]| shaping.iter().map(|shaping| shaping.within(&part)).collect();
        let key = MeasureKey { text: text.into(), shaping: shaping.map(own), ..measure_key(content, width) };
        let key = (key, content.align);
        if let Some(block) = inner.blocks.get(&key) {
            return (part.start, block);
        }
        let block = Arc::new(block(inner, content, &part, width));
        inner.blocks.insert(key, block.glyphs.len().max(1), block.clone(), most);
        (part.start, block)
    };
    parts.into_iter().map(kept).collect()
}

fn rasterize(system: &mut FontSystem, swash: &mut SwashCache, key: CacheKey) -> Option<(i32, i32, Arc<GlyphMask>)> {
    #[cfg(target_vendor = "apple")]
    if let Some(name) = apple::drawn_by_system(system.db(), key.font_id) {
        return apple::draw(name, key);
    }
    let image = swash.get_image_uncached(system, key)?;
    let (color, data) = match image.content {
        SwashContent::Mask => (false, image.data),
        SwashContent::SubpixelMask => (
            false,
            image
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| ((pixel[0] as u32 + pixel[1] as u32 + pixel[2] as u32) / 3) as u8)
                .collect(),
        ),
        SwashContent::Color => (true, image.data),
    };
    let mask = GlyphMask { width: image.placement.width, height: image.placement.height, color, data };
    Some((image.placement.left, image.placement.top, Arc::new(mask)))
}

impl Fonts {
    pub fn new() -> Fonts {
        let (locale, none) = ("en-US".to_owned(), fontdb::Database::new());
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let system = FontSystem::new_with_locale_and_db_and_fallback(locale, none, phone::Phone);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let system = FontSystem::new_with_locale_and_db(locale, none);
        Fonts {
            inner: Arc::new(Mutex::new(Inner {
                system,
                hinting: true,
                revision: 0,
                swash: SwashCache::new(),
                measured: Recent::new(MEASURE_CACHE_LIMIT),
                fitted: Recent::new(MEASURE_CACHE_LIMIT),
                shaped: Recent::new(SHAPED_CACHE_LIMIT),
                shaped_glyphs: 0,
                blocks: Kept::new(),
                told: false,
                masks: HashMap::new(),
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Adds a font from a file's bytes, and gives back its family's name.
    pub fn load(&self, data: Vec<u8>) -> String {
        let mut inner = self.lock();
        let database = inner.system.db_mut();
        let first = database.is_empty();
        let ids = database.load_font_source(fontdb::Source::Binary(Arc::new(data)));
        let family = ids
            .first()
            .and_then(|id| database.face(*id))
            .and_then(|face| face.families.first().map(|(name, _)| name.clone()))
            .unwrap_or_default();
        if first {
            database.set_sans_serif_family(family.clone());
        }
        fill_weights(database, &family);
        inner.forget();
        family
    }

    /// What's drawn then depends on the machine, so avoid it when testing exact pixels.
    pub fn load_system_fonts(&self) {
        let mut inner = self.lock();
        inner.system.db_mut().load_system_fonts();
        // It knows of no phone's.
        #[cfg(any(target_os = "ios", target_os = "android"))]
        inner.system.db_mut().load_fonts_dir(phone::FONTS);
        #[cfg(target_vendor = "apple")]
        {
            let database = inner.system.db_mut();
            apple::load(database);
            apple::FAMILIES.iter().for_each(|family| fill_weights(database, family));
        }
        inner.forget();
    }

    /// Uses the first of these families that there is wherever no other is asked for.
    pub fn prefer(&self, families: &[&str]) -> Option<String> {
        let mut inner = self.lock();
        let database = inner.system.db_mut();
        let loaded =
            |family: &&&str| database.faces().any(|face| face.families.iter().any(|(name, _)| name == **family));
        let family = families.iter().find(loaded)?.to_string();
        database.set_sans_serif_family(family.clone());
        fill_weights(database, &family);
        inner.forget();
        Some(family)
    }

    pub fn fitted_text(&self, content: &TextContent, width: f32) -> Arc<str> {
        fitted(&mut self.lock(), content, width).0.text
    }

    pub fn place(
        &self,
        content: &TextContent,
        width: f32,
        origin: Point,
        scale: f32,
        seen: Option<Rect>,
        part: Option<&Range<usize>>,
    ) -> PlacedText {
        let mut inner = self.lock();
        let (shown, cut) = fitted(&mut inner, content, width);
        let room = room_for(&mut inner, content, &shown, width);
        let content = &shown;
        let text = shape(&mut inner, content, room);
        let Inner { system, swash, masks, .. } = &mut *inner;
        if masks.len() >= MASK_CACHE_LIMIT {
            masks.clear();
        }
        let near = seen.map(|seen| (seen.y / scale - origin.y, seen.bottom() / scale - origin.y));
        let (first, last) = near.map_or((0, text.lines.len()), |(above, below)| {
            (
                text.lines.partition_point(|line| line.top + line.height * 1.5 < above),
                text.lines.partition_point(|line| line.top - line.height * 0.5 <= below),
            )
        });
        // The dots stand for all that was cut.
        let shown_at = |at: usize| match &cut {
            Some(cut) if at >= cut.end => at - cut.end + cut.start + ELLIPSIS.len(),
            Some(cut) => at.min(cut.start),
            None => at,
        };
        let part = part.map_or(0..usize::MAX, |part| shown_at(part.start)..shown_at(part.end));
        let first = first.max(text.lines.partition_point(|line| line.part.end <= part.start));
        let last = last.min(text.lines.partition_point(|line| line.part.start < part.end));
        let mut placed = PlacedText::default();
        for (line, shaped) in text.lines[first..last.max(first)].iter().zip(&text.shaped[first..last.max(first)]) {
            for glyph in &shaped.block.glyphs[shaped.glyphs.clone()] {
                if glyph.metadata == IS_ROOM || !part.contains(&(shaped.start + glyph.start)) {
                    continue;
                }
                let physical = glyph.physical((origin.x * scale, (origin.y + shaped.baseline) * scale), scale);
                let mask = masks
                    .entry(physical.cache_key)
                    .or_insert_with(|| rasterize(system, swash, physical.cache_key))
                    .clone();
                if let Some((left, top, mask)) = mask.filter(|(_, _, mask)| mask.width > 0) {
                    let style = content.spans.as_ref().and_then(|spans| spans.at(shaped.start + glyph.start));
                    let color = style.and_then(|style| style.color);
                    placed.glyphs.push(PlacedGlyph { x: physical.x + left, y: physical.y - top, mask, color });
                }
            }
            if let Some(spans) = &content.spans {
                decorate(&mut placed, spans, line, &part, origin, scale);
            }
        }
        placed
    }
}

fn whole_pixels(rect: Rect, scale: f32) -> Rect {
    let edge = |at: f32| (at * scale).round() / scale;
    let (left, top) = (edge(rect.x), edge(rect.y));
    Rect::new(left, top, edge(rect.right()) - left, edge(rect.bottom()) - top)
}

fn decorate(placed: &mut PlacedText, spans: &Spans, line: &TextLine, only: &Range<usize>, origin: Point, scale: f32) {
    for TextSpan { part, style } in spans.within(&line.part) {
        let part = part.start.max(only.start)..part.end.min(only.end);
        if part.is_empty() {
            continue;
        }
        if style.highlight.is_none() && style.underline != Some(true) && style.strike != Some(true) {
            continue;
        }
        let size = line.letter_at(part.start.max(line.part.start)).map_or(line.height, |letter| letter.size);
        let thick = (size / 14.0 * scale).round().max(1.0) / scale;
        for (left, width) in line.stretches(part.start, part.end) {
            let ruled = |down: f32| {
                let top = ((origin.y + line.baseline + down) * scale).round() / scale;
                let rect = whole_pixels(Rect::new(origin.x + left, top, width, thick), scale);
                (Rect { y: top, height: thick, ..rect }, style.color)
            };
            if let Some(color) = style.highlight {
                let (top, height) = line.of_size(size);
                let rect = Rect::new(origin.x + left, origin.y + top, width, height);
                placed.behind.push((whole_pixels(rect, scale), color));
            }
            placed.over.extend((style.underline == Some(true)).then(|| ruled(size * 0.1)));
            placed.over.extend((style.strike == Some(true)).then(|| ruled(size * -0.3)));
        }
    }
}

/// The glyphs of a line as letters. Several can make up one, and one can be several, as `fi` often is.
fn letters(text: &str, glyphs: &[LayoutGlyph], base: f32) -> Vec<Letter> {
    let mut letters: Vec<Letter> = Vec::with_capacity(glyphs.len());
    for glyph in glyphs {
        let (part, leftward) = (glyph.start..glyph.end, glyph.level.is_rtl());
        if let Some(last) = letters.last_mut().filter(|last| last.part.start <= part.start && part.end <= last.part.end)
        {
            last.width = (glyph.x + glyph.w - last.left).max(last.width);
            continue;
        }
        let size = if glyph.metadata == IS_ROOM { base } else { glyph.font_size };
        let ends: Vec<usize> = match glyph.end - glyph.start {
            1 => Vec::new(),
            _ => text[part.clone()].grapheme_indices(true).skip(1).map(|(at, _)| part.start + at).collect(),
        };
        let width = glyph.w / (ends.len() + 1) as f32;
        let starts = std::iter::once(part.start).chain(ends.iter().copied());
        let split = starts.zip(ends.iter().copied().chain([part.end])).enumerate().map(|(place, (from, to))| {
            let place = if leftward { ends.len() - place } else { place };
            Letter { part: from..to, left: glyph.x + width * place as f32, width, size, leftward }
        });
        let before = letters.len();
        letters.extend(split);
        if leftward {
            letters[before..].reverse();
        }
    }
    // A paragraph that starts from the right has its glyphs from there too.
    letters.sort_by(|one, other| one.left.total_cmp(&other.left));
    letters
}

fn shape(inner: &mut Inner, content: &TextContent, width: f32) -> Arc<Shaped> {
    let key = (measure_key(content, width), content.align);
    let length = content.text.len();
    if let Some(shaped) = inner.shaped.get(&key, length) {
        return shaped.clone();
    }
    let blocks = blocks(inner, content, width);
    let (mut shaped, mut lines, mut down) = (Vec::new(), Vec::new(), 0.0);
    // The first line has nothing over it.
    let raised = blocks[0].1.lines[0].leading * 0.5;
    for (start, block) in blocks {
        for BlockLine { glyphs, line, leading } in &block.lines {
            let baseline = down + line.baseline - raised;
            let moved =
                |letter: &Letter| Letter { part: start + letter.part.start..start + letter.part.end, ..letter.clone() };
            lines.push(TextLine {
                part: start + line.part.start..start + line.part.end,
                top: down + line.top + leading * 0.5 - raised,
                baseline,
                letters: line.letters.iter().map(moved).collect(),
                ..*line
            });
            shaped.push(ShapedLine { block: block.clone(), glyphs: glyphs.clone(), start, baseline });
        }
        down += block.height + content.paragraph_space;
    }
    let counted = if length < LONG { length } else { 0 };
    if inner.shaped_glyphs + counted > SHAPED_GLYPHS_LIMIT {
        inner.shaped.clear_short();
        inner.shaped_glyphs = 0;
    }
    inner.shaped_glyphs += counted;
    let done = Arc::new(Shaped { shaped, lines: lines.into() });
    inner.shaped.insert(key, length, done.clone());
    done
}

const ELLIPSIS: &str = "\u{2026}";

/// The room to lay out what `fitted` gives, as what was cut to fit is one line however near the edge it comes.
fn room_for(inner: &mut Inner, content: &TextContent, shown: &TextContent, width: f32) -> f32 {
    let one_line = match content.truncate {
        Truncate::None => false,
        _ if content.align == TextAlign::Start => true,
        Truncate::Clip => shape(inner, shown, f32::INFINITY).lines[0].right() > width,
        Truncate::End | Truncate::Middle => false,
    };
    if one_line { f32::INFINITY } else { width }
}

fn cut_to(content: &TextContent, line: &str, cut: &Cut) -> TextContent {
    let whole = TextContent { truncate: Truncate::None, ..content.clone() };
    let Some(cut) = cut else { return TextContent { text: line.into(), ..whole } };
    let text = format!("{}{ELLIPSIS}{}", &line[..cut.start], &line[cut.end..]);
    let spans = content.spans.as_ref().map(|spans| spans.moved(cut, ELLIPSIS.len()));
    TextContent { text: text.into(), spans, ..whole }
}

fn fitted(inner: &mut Inner, content: &TextContent, width: f32) -> (TextContent, Cut) {
    if content.truncate == Truncate::None {
        return (content.clone(), None);
    }
    let line = &content.text[paragraphs(&content.text)[0].clone()];
    let whole = cut_to(content, line, &None);
    if !width.is_finite() || content.truncate == Truncate::Clip {
        return (whole, None);
    }
    let key = measure_key(content, width);
    if let Some(cut) = inner.fitted.get(&key, content.text.len()) {
        return (cut_to(content, line, cut), cut.clone());
    }
    let shaped = shape(inner, &whole, f32::INFINITY);
    let mut letters: Vec<&Letter> = shaped.lines[0].letters.iter().collect();
    letters.sort_by_key(|letter| letter.part.start);
    let length: f32 = letters.iter().map(|letter| letter.width).sum();
    let cut = (length > width + 0.5).then(|| {
        let dots = TextContent { text: ELLIPSIS.into(), spans: None, ..whole.clone() };
        let room = (width - shape(inner, &dots, f32::INFINITY).lines[0].right()).max(0.0);
        let head_room = if content.truncate == Truncate::Middle { room * 0.5 } else { room };
        let mut taken = 0.0;
        let mut takes = |letter: &&&Letter, most: f32| {
            let fits = taken + letter.width <= most;
            taken += if fits { letter.width } else { 0.0 };
            fits
        };
        let head_end = letters.iter().take_while(|letter| takes(letter, head_room)).last().map_or(0, |at| at.part.end);
        let tail_start = match content.truncate {
            Truncate::Middle => {
                let tail = letters.iter().rev().take_while(|letter| takes(letter, room)).last();
                tail.map_or(line.len(), |letter| letter.part.start).max(head_end)
            }
            _ => line.len(),
        };
        line[..head_end].trim_end().len()..line.len() - line[tail_start..].trim_start().len()
    });
    let shown = cut_to(content, line, &cut);
    inner.fitted.insert(key, content.text.len(), cut.clone());
    (shown, cut)
}

impl TextMeasure for Fonts {
    fn fonts(&self) -> Option<&Fonts> {
        Some(self)
    }

    fn set_hinting(&self, hinting: bool) {
        let mut inner = self.lock();
        if inner.hinting != hinting {
            inner.hinting = hinting;
            inner.forget();
        }
    }

    fn revision(&self) -> u64 {
        self.lock().revision
    }

    fn lines(&self, content: &TextContent, max_width: f32) -> Arc<[TextLine]> {
        let mut inner = self.lock();
        if content.truncate == Truncate::None {
            return shape(&mut inner, content, max_width).lines.clone();
        }
        let (shown, cut) = fitted(&mut inner, content, max_width);
        let room = room_for(&mut inner, content, &shown, max_width);
        let lines = shape(&mut inner, &shown, room).lines.clone();
        let Some(cut) = cut else { return lines };
        // The dots stand for all that was cut.
        let real = |at: usize, end: bool| match at {
            at if at < cut.start || (end && at == cut.start) => at,
            at if at < cut.start + ELLIPSIS.len() => cut.start,
            at => at - cut.start - ELLIPSIS.len() + cut.end,
        };
        let real = |part: &Range<usize>| real(part.start, false)..real(part.end, true);
        let mut lines = lines.to_vec();
        for line in &mut lines {
            line.part = real(&line.part);
            line.letters.iter_mut().for_each(|letter| letter.part = real(&letter.part));
        }
        lines.into()
    }

    fn measure(&self, content: &TextContent, max_width: f32) -> Size {
        let mut inner = self.lock();
        let key = measure_key(content, max_width);
        let length = content.text.len();
        if let Some(size) = inner.measured.get(&key, length) {
            return *size;
        }
        let fitted = fitted(&mut inner, content, max_width);
        let (content, max_width, most) = match content.truncate {
            Truncate::None => (content, max_width, f32::INFINITY),
            Truncate::Clip => (&fitted.0, f32::INFINITY, max_width),
            Truncate::End | Truncate::Middle => (&fitted.0, f32::INFINITY, f32::INFINITY),
        };
        let blocks = blocks(&mut inner, content, max_width);
        let width = blocks.iter().map(|(_, block)| block.width).fold(0.0, f32::max);
        let tall: f32 = blocks.iter().map(|(_, block)| block.height).sum();
        let mut lines = blocks.iter().flat_map(|(_, block)| &block.lines);
        let first = lines.next().map_or(0.0, |line| line.leading);
        let last = lines.next_back().map_or(first, |line| line.leading);
        let between = (blocks.len() - 1) as f32 * content.paragraph_space;
        let size = Size::new(width.ceil().min(most), tall + between - (first + last) * 0.5);
        inner.measured.insert(key, length, size);
        size
    }
}

#[cfg(test)]
mod tests {
    use super::measure_key;
    use crate::element::{Element, Kind, text};

    #[test]
    fn text_in_another_weight_is_measured_afresh() {
        let key = |element: Element<()>| match &element.kind {
            Kind::Text(content) => measure_key(content, 100.0),
            _ => unreachable!("it's text"),
        };
        assert!(key(text("Films").weight(400)) != key(text("Films").weight(600)));
        assert!(key(text("Films").weight(600)) == key(text("Films").weight(600)));
    }
}
