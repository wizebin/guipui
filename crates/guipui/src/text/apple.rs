//! Apple's fonts for Chinese, which come in a format that only Apple's own systems can draw. They're shaped as any other
//! font is, and their letters are drawn by the system.

use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};
use std::sync::Arc;

use cosmic_text::{CacheKey, CacheKeyFlags, fontdb};
#[cfg(target_os = "ios")]
use objc2_core_foundation::{CFArray, CFLocale};
use objc2_core_foundation::{CFRetained, CFString, CGAffineTransform, CGPoint, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGContext, CGImageAlphaInfo};
use objc2_core_text::{CTFont, CTFontOrientation, CTFontTableOptions};

use crate::text::fonts::GlyphMask;

struct Face {
    name: &'static str,
    family: &'static str,
    weight: u16,
}

const fn face(name: &'static str, family: &'static str, weight: u16) -> Face {
    Face { name, family, weight }
}

const FACES: [Face; 6] = [
    face("PingFangSC-Regular", SIMPLIFIED, 400),
    face("PingFangSC-Semibold", SIMPLIFIED, 600),
    face("PingFangTC-Regular", TRADITIONAL, 400),
    face("PingFangTC-Semibold", TRADITIONAL, 600),
    face("PingFangHK-Regular", HONG_KONG, 400),
    face("PingFangHK-Semibold", HONG_KONG, 600),
];
const SIMPLIFIED: &str = "PingFang SC";
const TRADITIONAL: &str = "PingFang TC";
const HONG_KONG: &str = "PingFang HK";
pub const FAMILIES: [&str; 3] = [SIMPLIFIED, TRADITIONAL, HONG_KONG];

/// What shaping reads. The rest is for drawing, or for the weights in between, whose widths the system has worked out.
const TABLES: [[u8; 4]; 8] = [*b"BASE", *b"GSUB", *b"OS/2", *b"cmap", *b"head", *b"maxp", *b"name", *b"post"];
/// How many widths there are, at the end of `hhea`.
const WIDTHS_AT: usize = 34;
/// The skew of a font that has no italic of its own, which is 14 degrees.
const SLANT: f64 = 0.249_328;

fn named(name: &str, size: f64) -> Option<CFRetained<CTFont>> {
    // SAFETY: the matrix may be null, and is then none.
    let font = unsafe { CTFont::with_name(&CFString::from_str(name), size, null()) };
    // SAFETY: it only reads the name. Another font is given where there's none of this one.
    (unsafe { font.post_script_name() }.to_string() == name).then_some(font)
}

fn table(font: &CTFont, tag: [u8; 4]) -> Option<Vec<u8>> {
    // SAFETY: a font without this table gives none.
    unsafe { font.table(u32::from_be_bytes(tag), CTFontTableOptions::NoOptions) }.map(|data| data.to_vec())
}

/// Each letter's width and no more, as wide as it is in this weight.
fn widths(font: &CTFont, count: u16) -> Vec<u8> {
    let glyphs: Vec<u16> = (0..count).collect();
    let mut advances = vec![CGSize::ZERO; glyphs.len()];
    // SAFETY: both have room for as many as it's told of.
    unsafe {
        let glyphs = NonNull::from(&glyphs[..]).cast();
        font.advances_for_glyphs(CTFontOrientation::Horizontal, glyphs, advances.as_mut_ptr(), count as isize);
    }
    advances.iter().flat_map(|advance| [(advance.width.round() as u16).to_be_bytes(), [0, 0]]).flatten().collect()
}

/// A font file of these tables, which have to be in the order of their names.
fn file(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let (count, mut at) = (tables.len() as u16, 12 + tables.len() * 16);
    let power = count.ilog2() as u16;
    let mut made = 0x0001_0000_u32.to_be_bytes().to_vec();
    for number in [count, 16 << power, power, count * 16 - (16 << power)] {
        made.extend(number.to_be_bytes());
    }
    for (tag, data) in tables {
        made.extend(tag);
        made.extend([0; 4]);
        made.extend((at as u32).to_be_bytes());
        made.extend((data.len() as u32).to_be_bytes());
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        made.extend(data);
        made.resize(made.len().next_multiple_of(4), 0);
    }
    made
}

fn shapes(name: &str) -> Option<Vec<u8>> {
    // SAFETY: it only reads a number.
    let units = unsafe { named(name, 16.0)?.units_per_em() };
    let font = named(name, units.into())?;
    let mut tables: Vec<([u8; 4], Vec<u8>)> =
        TABLES.iter().filter_map(|tag| Some((*tag, table(&font, *tag)?))).collect();
    let most = &tables.iter().find(|(tag, _)| tag == b"maxp")?.1;
    let count = u16::from_be_bytes([*most.get(4)?, *most.get(5)?]);
    let mut across = table(&font, *b"hhea")?;
    across.get_mut(WIDTHS_AT..WIDTHS_AT + 2)?.copy_from_slice(&count.to_be_bytes());
    tables.push((*b"hhea", across));
    tables.push((*b"hmtx", widths(&font, count)));
    tables.sort_by_key(|(tag, _)| *tag);
    Some(file(&tables))
}

/// Adds those the system has, but for any that came from a file already.
pub fn load(database: &mut fontdb::Database) {
    let had = |family: &str| database.faces().any(|face| face.families.iter().any(|(name, _)| name == family));
    let missing: Vec<&Face> = FACES.iter().filter(|face| !had(face.family)).collect();
    for Face { name, family, weight } in missing {
        let Some(data) = shapes(name) else { continue };
        database.push_face_info(fontdb::FaceInfo {
            id: fontdb::ID::dummy(),
            source: fontdb::Source::Binary(Arc::new(data)),
            index: 0,
            families: vec![(family.to_string(), fontdb::Language::English_UnitedStates)],
            post_script_name: name.to_string(),
            style: fontdb::Style::Normal,
            weight: fontdb::Weight(*weight),
            stretch: fontdb::Stretch::Normal,
            monospaced: false,
        });
    }
}

/// Which of them the system draws. One of the same name from a file has its own shapes.
pub fn drawn_by_system(database: &fontdb::Database, id: fontdb::ID) -> Option<&'static str> {
    let face = database.face(id).filter(|face| matches!(face.source, fontdb::Source::Binary(_)))?;
    FACES.iter().map(|face| face.name).find(|name| *name == face.post_script_name)
}

/// How far right of the pen the picture starts, how far above it, and the picture.
pub fn draw(name: &str, key: CacheKey) -> Option<(i32, i32, Arc<GlyphMask>)> {
    let font = named(name, f32::from_bits(key.font_size_bits).into())?;
    let glyph = NonNull::from(&key.glyph_id);
    // SAFETY: it's told of one glyph and there is one, and it needn't say where that is on its own.
    let room = unsafe { font.bounding_rects_for_glyphs(CTFontOrientation::Horizontal, glyph, null_mut(), 1) };
    let slant = if key.flags.contains(CacheKeyFlags::FAKE_ITALIC) { SLANT } else { 0.0 };
    let (across, up) = (f64::from(key.x_bin.as_float()), f64::from(key.y_bin.as_float()));
    let (low, high) = (room.origin.y + up, room.origin.y + room.size.height + up);
    let left = (room.origin.x + across + (low * slant).min(0.0)).floor() - 1.0;
    let right = (room.origin.x + room.size.width + across + (high * slant).max(0.0)).ceil() + 1.0;
    let (bottom, top) = (low.floor() - 1.0, high.ceil() + 1.0);
    let empty = room.size.width <= 0.0 || room.size.height <= 0.0;
    let (width, height) = if empty { (0, 0) } else { ((right - left) as usize, (top - bottom) as usize) };
    let mut data = vec![0_u8; width * height];
    if !empty {
        // SAFETY: the picture has a byte for each pixel, and outlives what draws on it.
        unsafe {
            let onto = data.as_mut_ptr().cast::<c_void>();
            let context = CGBitmapContextCreate(onto, width, height, 8, width, None, CGImageAlphaInfo::Only.0)?;
            CGContext::set_should_smooth_fonts(Some(&context), false);
            CGContext::set_allows_font_subpixel_positioning(Some(&context), true);
            CGContext::set_should_subpixel_position_fonts(Some(&context), true);
            CGContext::set_should_subpixel_quantize_fonts(Some(&context), false);
            let lean = CGAffineTransform { a: 1.0, b: 0.0, c: slant, d: 1.0, tx: across - left, ty: up - bottom };
            CGContext::concat_ctm(Some(&context), lean);
            font.draw_glyphs(glyph, NonNull::from(&CGPoint::ZERO), 1, &context);
        }
    }
    let mask = GlyphMask { width: width as u32, height: height as u32, color: false, data };
    Some((left as i32, top as i32, Arc::new(mask)))
}

/// Which fonts write Chinese characters, the first first. Chinese and Japanese draw many of the same ones differently, so
/// it goes by which of the two comes first among the languages this person has chosen.
#[cfg(target_os = "ios")]
pub fn for_han() -> &'static [&'static str] {
    // SAFETY: that's what the system gives a list of.
    let chosen =
        CFLocale::preferred_languages().map(|list| unsafe { CFRetained::cast_unchecked::<CFArray<CFString>>(list) });
    for language in chosen.iter().flat_map(|list| list.iter()) {
        let language = language.to_string();
        if language.starts_with("ja") {
            return &["Hiragino Sans", SIMPLIFIED, "Apple SD Gothic Neo"];
        }
        if language.starts_with("zh") {
            return match language.as_str() {
                other if other.ends_with("-HK") || other.starts_with("zh-HK") => {
                    &[HONG_KONG, TRADITIONAL, "Hiragino Sans"]
                }
                other if other.contains("Hant") || other.ends_with("-TW") => &[TRADITIONAL, "Hiragino Sans"],
                _ => &[SIMPLIFIED, "Hiragino Sans"],
            };
        }
    }
    &[SIMPLIFIED, "Hiragino Sans", "Apple SD Gothic Neo"]
}
