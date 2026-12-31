//! Pictures from the bytes of a file.

use std::io::{Cursor, Error, Result};

#[cfg(feature = "pictures")]
use gif::{ColorOutput, DecodeOptions};
#[cfg(feature = "pictures")]
use image_webp::WebPDecoder;
#[cfg(feature = "pictures")]
use zune_jpeg::JpegDecoder;
#[cfg(feature = "pictures")]
use zune_jpeg::zune_core::bytestream::ZCursor;
#[cfg(feature = "pictures")]
use zune_jpeg::zune_core::colorspace::ColorSpace;
#[cfg(feature = "pictures")]
use zune_jpeg::zune_core::options::DecoderOptions;

use super::{Pixmap, sturdily};

const MOST_PIXELS: u64 = 1 << 28;

/// The number of the tag that says which way up a photo is.
#[cfg(feature = "pictures")]
const ORIENTATION: u16 = 0x0112;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Png,
    Jpeg,
    WebP,
    Gif,
}

fn format_of(bytes: &[u8]) -> Option<Format> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(Format::Png),
        [0xFF, 0xD8, 0xFF, ..] => Some(Format::Jpeg),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(Format::WebP),
        [b'G', b'I', b'F', b'8', ..] => Some(Format::Gif),
        _ => None,
    }
}

pub(super) fn decode(bytes: &[u8]) -> Result<Pixmap> {
    let format = format_of(bytes).ok_or_else(|| Error::other("it isn't a kind of picture that can be read"))?;
    let read = || match format {
        Format::Png => png(bytes),
        #[cfg(feature = "pictures")]
        Format::Jpeg => jpeg(bytes),
        #[cfg(feature = "pictures")]
        Format::WebP => webp(bytes),
        #[cfg(feature = "pictures")]
        Format::Gif => gif(bytes),
        #[cfg(not(feature = "pictures"))]
        _ => Err(Error::other(format!("{format:?} is only read with the feature `pictures`"))),
    };
    sturdily(read).unwrap_or_else(|| Err(Error::other("the picture is broken")))
}

/// A few bytes can claim any size.
fn check(width: u64, height: u64) -> Result<()> {
    match width.saturating_mul(height) {
        0 => Err(Error::other("the picture is empty")),
        1..=MOST_PIXELS => Ok(()),
        _ => Err(Error::other("the picture is too large")),
    }
}

fn png(bytes: &[u8]) -> Result<Pixmap> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(Error::other)?;
    check(reader.info().width.into(), reader.info().height.into())?;
    let mut data = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut data).map_err(Error::other)?;
    data.truncate(info.buffer_size());
    if info.color_type == png::ColorType::GrayscaleAlpha {
        data = data.as_chunks::<2>().0.iter().flat_map(|[gray, alpha]| [*gray, *gray, *gray, *alpha]).collect();
    }
    Ok(Pixmap::picture(info.width, info.height, data))
}

#[cfg(feature = "pictures")]
fn jpeg(bytes: &[u8]) -> Result<Pixmap> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().map_err(Error::other)?;
    let (width, height) = decoder.dimensions().ok_or_else(|| Error::other("the picture has no size"))?;
    check(width as u64, height as u64)?;
    let data = decoder.decode().map_err(Error::other)?;
    let turned = decoder.exif().map_or(1, |exif| orientation(exif));
    Ok(upright(Pixmap::picture(width as u32, height as u32, data), turned))
}

#[cfg(feature = "pictures")]
fn webp(bytes: &[u8]) -> Result<Pixmap> {
    let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(Error::other)?;
    let (width, height) = decoder.dimensions();
    check(width.into(), height.into())?;
    let mut data = vec![0; decoder.output_buffer_size().unwrap_or(0)];
    let has_alpha = decoder.has_alpha();
    decoder.read_image(&mut data).map_err(Error::other)?;
    if !has_alpha {
        data = data.as_chunks::<3>().0.iter().flat_map(|[red, green, blue]| [*red, *green, *blue, 255]).collect();
    }
    let turned = decoder.exif_metadata().ok().flatten().map_or(1, |exif| orientation(&exif));
    Ok(upright(Pixmap::picture(width, height, data), turned))
}

/// Its first frame, which may be only a part of the whole.
#[cfg(feature = "pictures")]
fn gif(bytes: &[u8]) -> Result<Pixmap> {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    let mut decoder = options.read_info(Cursor::new(bytes)).map_err(Error::other)?;
    let (width, height) = (u32::from(decoder.width()), u32::from(decoder.height()));
    check(width.into(), height.into())?;
    let frame = decoder.read_next_frame().map_err(Error::other)?;
    let frame = frame.ok_or_else(|| Error::other("the picture is empty"))?;
    let mut data = vec![0; width as usize * height as usize * 4];
    let (left, top, across) = (usize::from(frame.left), usize::from(frame.top), usize::from(frame.width));
    let shown = across.min((width as usize).saturating_sub(left)) * 4;
    if shown > 0 {
        for (row, pixels) in frame.buffer.chunks_exact(across * 4).enumerate() {
            let start = ((top + row) * width as usize + left) * 4;
            if let Some(line) = data.get_mut(start..start + shown) {
                line.copy_from_slice(&pixels[..shown]);
            }
        }
    }
    Ok(Pixmap::picture(width, height, data))
}

/// From 1 to 8, as EXIF counts them, where 1 is as it is.
#[cfg(feature = "pictures")]
fn orientation(exif: &[u8]) -> u16 {
    let tiff = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let big = tiff.starts_with(b"MM");
    let short = |at: usize| {
        let pair = tiff.get(at..)?.first_chunk::<2>()?;
        Some(if big { u16::from_be_bytes(*pair) } else { u16::from_le_bytes(*pair) })
    };
    let long = |at: usize| {
        let four = tiff.get(at..)?.first_chunk::<4>()?;
        Some(if big { u32::from_be_bytes(*four) } else { u32::from_le_bytes(*four) })
    };
    let found = || {
        let first = usize::try_from(long(4)?).ok().filter(|first| *first < tiff.len())?;
        let mut entries = (0..usize::from(short(first)?)).map(|place| first + 2 + place * 12);
        entries.find(|entry| short(*entry) == Some(ORIENTATION)).and_then(|entry| short(entry + 8))
    };
    found().filter(|turned| (1..=8).contains(turned)).unwrap_or(1)
}

#[cfg(feature = "pictures")]
fn upright(picture: Pixmap, turned: u16) -> Pixmap {
    if turned == 1 {
        return picture;
    }
    let (width, height) = (picture.width, picture.height);
    let (across, down) = if turned >= 5 { (height, width) } else { (width, height) };
    let mut data = Vec::with_capacity(picture.data.len());
    for row in 0..down {
        for column in 0..across {
            let (right, below) = (across - 1 - column, down - 1 - row);
            data.extend(match turned {
                2 => picture.pixel(right, row),
                3 => picture.pixel(right, below),
                4 => picture.pixel(column, below),
                5 => picture.pixel(row, column),
                6 => picture.pixel(row, right),
                7 => picture.pixel(below, right),
                _ => picture.pixel(below, column),
            });
        }
    }
    Pixmap::picture(across, down, data)
}
