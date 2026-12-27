use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard};

use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, CacheKeyFlags, Family, FontSystem, LayoutGlyph, Metrics, Shaping, Style,
    SwashCache, SwashContent, Weight, fontdb,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::element::{TextContent, Truncate};
use crate::geometry::{Point, Rect, Size};
use crate::paint::Color;
use crate::style::TextAlign;
use crate::text::line::{Letter, TextLine};
use crate::text::recent::{LONG, Recent};
use crate::text::rich::{Shaping as SpanShaping, Spans, TextSpan};
use crate::text::{TextMeasure, paragraphs, plain_breaks};

pub const LINE_SPACING: f32 = 1.2;

fn leading(font_size: f32) -> f32 {
    font_size * (LINE_SPACING - 1.0)
}

const WRAP_SLACK: f32 = 0.5;

const MEASURE_CACHE_LIMIT: usize = 16_384;
const SHAPED_CACHE_LIMIT: usize = 4_096;
const SHAPED_GLYPHS_LIMIT: usize = 250_000;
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

type MeasureKey = (Arc<str>, u32, Option<Arc<str>>, u32, Truncate, u16, Option<Arc<[SpanShaping]>>);

struct ShapedLine {
    glyphs: Range<usize>,
    /// Where its paragraph starts in the whole text, which the glyphs count from.
    start: usize,
    baseline: f32,
}

struct Shaped {
    glyphs: Vec<LayoutGlyph>,
    shaped: Vec<ShapedLine>,
    lines: Arc<[TextLine]>,
}

/// What was cut from a text to make it fit: the bytes between the two.
type Cut = Option<Range<usize>>;

struct Inner {
    system: FontSystem,
    hinting: bool,
    swash: SwashCache,
    measured: Recent<MeasureKey, Size>,
    fitted: Recent<MeasureKey, Cut>,
    shaped: Recent<(MeasureKey, TextAlign), Arc<Shaped>>,
    shaped_glyphs: usize,
    told: bool,
    masks: HashMap<CacheKey, Option<(i32, i32, Arc<GlyphMask>)>>,
}

impl Inner {
    fn forget(&mut self) {
        self.measured.clear();
        self.fitted.clear();
        self.shaped.clear();
        self.shaped_glyphs = 0;
    }
}

fn measure_key(content: &TextContent, width: f32) -> MeasureKey {
    (
        content.text.clone(),
        content.size.to_bits(),
        content.font.clone(),
        width.to_bits(),
        content.truncate,
        content.weight,
        content.spans.as_ref().and_then(Spans::shaping).cloned(),
    )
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
fn metrics(size: f32) -> Metrics {
    let size = if size.is_finite() { size.max(STAND_IN_SIZE) } else { STAND_IN_SIZE };
    Metrics::new(size, size * LINE_SPACING)
}

/// The library knows nothing of elements among the words, so each is a letter too small to see with room after it. A
/// line can break on either side of this one, and any font has it.
const STAND_IN: &str = "\u{2014}";
const STAND_IN_SIZE: f32 = 0.01;
const IS_ROOM: usize = 1;

fn attributes<'a>(content: &'a TextContent, shaping: Option<&'a SpanShaping>, hinting: bool) -> Attrs<'a> {
    let font = shaping.and_then(|shaping| shaping.font.as_ref()).or(content.font.as_ref());
    let attrs = match font {
        Some(family) => Attrs::new().family(Family::Name(family)),
        None => Attrs::new(),
    }
    .weight(Weight(shaping.and_then(|shaping| shaping.weight).unwrap_or(content.weight)))
    .cache_key_flags(if hinting { CacheKeyFlags::empty() } else { CacheKeyFlags::DISABLE_HINTING });
    let Some(shaping) = shaping else { return attrs };
    let attrs = if shaping.italic == Some(true) { attrs.style(Style::Italic) } else { attrs };
    match shaping.room() {
        Some(room) => attrs
            .metadata(IS_ROOM)
            .metrics(Metrics::new(STAND_IN_SIZE, room.height * LINE_SPACING))
            .letter_spacing(room.width / STAND_IN_SIZE),
        None => attrs.metrics(metrics(shaping.size().unwrap_or(content.size))),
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

fn buffer(inner: &mut Inner, content: &TextContent, max_width: f32) -> Buffer {
    let text = if has_none(inner) { "" } else { &*content.text };
    let Inner { system, hinting, .. } = inner;
    let hinting = *hinting;
    let mut buffer = Buffer::new(system, metrics(content.size));
    // A box snapped to pixels can be a hair narrower than its text measured.
    buffer.set_size(system, max_width.is_finite().then_some(max_width + WRAP_SLACK), None);
    let align = match content.align {
        TextAlign::Start => None,
        TextAlign::Center => Some(Align::Center),
        TextAlign::End => Some(Align::End),
    };
    let plain = attributes(content, None, hinting);
    match content.spans.as_ref().and_then(Spans::shaping) {
        None => buffer.set_text(system, &plain_breaks(text, ""), &plain, Shaping::Advanced, align),
        Some(shaping) => {
            // A line is only as tall as what says how tall it is.
            let plain = plain.metrics(metrics(content.size));
            let whole = |at: usize| text.floor_char_boundary(at.min(text.len()));
            let (mut parts, mut done) = (Vec::with_capacity(shaping.len() * 2 + 1), 0);
            for shaping in shaping.iter() {
                let (from, to) = (whole(shaping.part.start).max(done), whole(shaping.part.end));
                if to <= from {
                    continue;
                }
                parts.push((plain_breaks(&text[done..from], &text[from..]), plain.clone()));
                let shown = plain_breaks(&text[from..to], &text[to..]);
                let shown = if shaping.room().is_some() { STAND_IN.into() } else { shown };
                parts.push((shown, attributes(content, Some(shaping), hinting)));
                done = to;
            }
            parts.push((plain_breaks(&text[done..], ""), plain.clone()));
            parts.retain(|(part, _)| !part.is_empty());
            let parts = parts.iter().map(|(part, attributes)| (&**part, attributes.clone()));
            buffer.set_rich_text(system, parts, &plain, Shaping::Advanced, align);
        }
    }
    buffer.shape_until_scroll(system, false);
    buffer
}

fn rasterize(system: &mut FontSystem, swash: &mut SwashCache, key: CacheKey) -> Option<(i32, i32, Arc<GlyphMask>)> {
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
        let system = FontSystem::new_with_locale_and_db("en-US".to_owned(), fontdb::Database::new());
        Fonts {
            inner: Arc::new(Mutex::new(Inner {
                system,
                hinting: true,
                swash: SwashCache::new(),
                measured: Recent::new(MEASURE_CACHE_LIMIT),
                fitted: Recent::new(MEASURE_CACHE_LIMIT),
                shaped: Recent::new(SHAPED_CACHE_LIMIT),
                shaped_glyphs: 0,
                told: false,
                masks: HashMap::new(),
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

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
        inner.forget();
    }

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
    ) -> PlacedText {
        let mut inner = self.lock();
        let unwrapped = goes_on(content);
        let content = &fitted(&mut inner, content, width).0;
        let text = shape(&mut inner, content, if unwrapped { f32::INFINITY } else { width });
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
        let mut placed = PlacedText::default();
        for (line, shaped) in text.lines[first..last.max(first)].iter().zip(&text.shaped[first..last.max(first)]) {
            for glyph in &text.glyphs[shaped.glyphs.clone()] {
                if glyph.metadata == IS_ROOM {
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
                decorate(&mut placed, spans, line, origin, scale);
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

fn decorate(placed: &mut PlacedText, spans: &[TextSpan], line: &TextLine, origin: Point, scale: f32) {
    let near = |span: &&TextSpan| span.part.start < line.part.end && span.part.end > line.part.start;
    for TextSpan { part, style } in spans.iter().filter(near) {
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
fn letters(text: &str, start: usize, glyphs: &[LayoutGlyph], base: f32) -> Vec<Letter> {
    let mut letters: Vec<Letter> = Vec::with_capacity(glyphs.len());
    for glyph in glyphs {
        let (part, leftward) = (start + glyph.start..start + glyph.end, glyph.level.is_rtl());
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
    let buffer = buffer(inner, content, width);
    let starts = paragraphs(&content.text);
    let varied = content.spans.as_ref().is_some_and(|spans| spans.shaping().is_some());
    let (mut glyphs, mut shaped, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    let mut raised = None;
    for run in buffer.layout_runs() {
        let start = starts.get(run.line_i).map_or(0, |part| part.start);
        let own = if varied { run.line_height / LINE_SPACING } else { content.size };
        let raised = *raised.get_or_insert(leading(own) * 0.5);
        let baseline = run.line_y - raised;
        let letters = letters(&content.text, start, run.glyphs, content.size);
        let part =
            match (run.glyphs.iter().map(|glyph| glyph.start).min(), run.glyphs.iter().map(|glyph| glyph.end).max()) {
                (Some(first), Some(last)) => start + first..start + last,
                _ => start..start,
            };
        let empty_at = match (content.align, width.is_finite()) {
            (TextAlign::Center, true) => width * 0.5,
            (TextAlign::End, true) => width,
            _ => 0.0,
        };
        lines.push(TextLine {
            part,
            top: run.line_top + if varied { leading(own) * 0.5 - raised } else { 0.0 },
            height: own,
            baseline,
            letters,
            leftward: run.rtl,
            empty_at,
        });
        shaped.push(ShapedLine { glyphs: glyphs.len()..glyphs.len() + run.glyphs.len(), start, baseline });
        glyphs.extend_from_slice(run.glyphs);
    }
    if lines.is_empty() {
        let size = content.size;
        lines.push(TextLine {
            part: 0..0,
            top: 0.0,
            height: size,
            baseline: size * 0.8,
            letters: Vec::new(),
            leftward: false,
            empty_at: 0.0,
        });
        shaped.push(ShapedLine { glyphs: 0..0, start: 0, baseline: size * 0.8 });
    }
    let counted = if length < LONG { glyphs.len() } else { 0 };
    if inner.shaped_glyphs + counted > SHAPED_GLYPHS_LIMIT {
        inner.shaped.clear_short();
        inner.shaped_glyphs = 0;
    }
    inner.shaped_glyphs += counted;
    let done = Arc::new(Shaped { glyphs, shaped, lines: lines.into() });
    inner.shaped.insert(key, length, done.clone());
    done
}

const ELLIPSIS: &str = "\u{2026}";

/// What was cut to fit is one line, however near the edge it comes.
fn goes_on(content: &TextContent) -> bool {
    content.truncate != Truncate::None && content.align == TextAlign::Start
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
    if !width.is_finite() {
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

    fn lines(&self, content: &TextContent, max_width: f32) -> Arc<[TextLine]> {
        let mut inner = self.lock();
        if content.truncate == Truncate::None {
            return shape(&mut inner, content, max_width).lines.clone();
        }
        let (shown, cut) = fitted(&mut inner, content, max_width);
        let width = if goes_on(content) { f32::INFINITY } else { max_width };
        let lines = shape(&mut inner, &shown, width).lines.clone();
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
        let (content, max_width) = match content.truncate {
            Truncate::None => (content, max_width),
            _ => (&fitted.0, f32::INFINITY),
        };
        let buffer = buffer(&mut inner, content, max_width);
        let varied = content.spans.as_ref().is_some_and(|spans| spans.shaping().is_some());
        let (mut width, mut tall, mut lines) = (0.0f32, 0.0, 0usize);
        let (mut first, mut last) = (None, 0.0);
        for run in buffer.layout_runs() {
            width = width.max(run.line_w);
            tall += run.line_height;
            lines += 1;
            last = run.line_height;
            first.get_or_insert(last);
        }
        let height = match first.filter(|_| varied) {
            Some(first) => tall - (first + last) * 0.5 * (1.0 - 1.0 / LINE_SPACING),
            None => lines.max(1) as f32 * content.size * LINE_SPACING - leading(content.size),
        };
        let size = Size::new(width.ceil(), height);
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
