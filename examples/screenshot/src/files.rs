use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::NaiveDateTime;
use gif::{ColorOutput, DecodeOptions};
use guipui::geometry::Point;
use guipui::paint::canvas::Canvas;
use guipui::paint::image::Pixmap;
use png::{BitDepth, ColorType, Compression, PixelDimensions, SrgbRenderingIntent, Unit};

use crate::capture::{Capture, Shot, Target, take};
use crate::display::Display;
use crate::picture::fitted;
use crate::recorder::{Control, Plan, record};

const THUMB: (u32, u32) = (640, 400);
const DOTS_PER_METRE: f32 = 72.0 / 0.0254;

#[derive(Clone)]
pub struct Thumb {
    pub canvas: Canvas,
    pub width: u32,
    pub height: u32,
}

impl Thumb {
    pub fn new(picture: Pixmap) -> Thumb {
        let (width, height) = (picture.width, picture.height);
        let small = fitted(picture, THUMB.0, THUMB.1);
        let canvas = Canvas::new(small.width, small.height);
        canvas.draw(|painter| painter.picture(&small, Point::ZERO));
        Thumb { canvas, width, height }
    }
}

#[derive(Clone)]
pub struct Saved {
    pub path: PathBuf,
    pub thumb: Thumb,
}

pub fn is_gif(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|extension| extension.eq_ignore_ascii_case("gif"))
}

pub fn free_path(
    folder: &Path,
    kind: &str,
    now: NaiveDateTime,
    extension: &str,
    taken: impl Fn(&Path) -> bool,
) -> PathBuf {
    let stem = format!("{kind} {}", now.format("%Y-%m-%d at %H.%M.%S"));
    let named = |count: u32| match count {
        1 => folder.join(format!("{stem}.{extension}")),
        _ => folder.join(format!("{stem} ({count}).{extension}")),
    };
    (1..).map(named).find(|path| !taken(path)).unwrap_or_else(|| named(1))
}

/// Writes beside the real name first, so a half-written file is never left under it.
/// Never through a link somebody has put there.
fn fresh(path: &Path) -> std::io::Result<File> {
    fs::remove_file(path).ok();
    File::create_new(path)
}

fn write_whole(path: &Path, write: impl FnOnce(BufWriter<File>) -> Result<bool, String>) -> Result<bool, String> {
    let folder = path.parent().unwrap_or(Path::new("."));
    if !folder.is_dir() {
        return Err(format!("{} isn't there. Choose another folder.", folder.display()));
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = folder.join(format!(".{name}.part"));
    let words = |error: std::io::Error| format!("It couldn't be saved in {}: {error}", folder.display());
    let done = fresh(&part).map_err(words).and_then(|file| write(BufWriter::new(file)));
    if done == Ok(true) {
        fs::rename(&part, path).map_err(words)?;
    } else {
        fs::remove_file(&part).ok();
    }
    done
}

pub fn encode_png(out: impl Write, shot: &Shot) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(out, shot.picture.width, shot.picture.height);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(Compression::Fast);
    encoder.set_source_srgb(SrgbRenderingIntent::Perceptual);
    let dots = (shot.scale * DOTS_PER_METRE).round() as u32;
    encoder.set_pixel_dims(Some(PixelDimensions { xppu: dots, yppu: dots, unit: Unit::Meter }));
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&shot.picture.data)?;
    writer.finish()
}

pub fn shoot(
    capture: &dyn Capture,
    displays: &[Display],
    target: Target,
    folder: &Path,
    now: NaiveDateTime,
) -> Result<Saved, String> {
    let shot = take(capture, displays, target).map_err(|fault| fault.to_string())?;
    let path = free_path(folder, "Screenshot", now, "png", Path::exists);
    write_whole(&path, |out| {
        encode_png(out, &shot).map(|()| true).map_err(|error| format!("It couldn't be saved: {error}"))
    })?;
    Ok(Saved { path, thumb: Thumb::new(shot.picture) })
}

pub fn record_gif(
    capture: &dyn Capture,
    plan: &Plan,
    folder: &Path,
    now: NaiveDateTime,
    control: &Control,
    progress: &dyn Fn(Duration),
) -> Result<Option<Saved>, String> {
    let path = free_path(folder, "Recording", now, "gif", Path::exists);
    let kept = write_whole(&path, |out| {
        let mut out = record(capture, plan, out, control, progress)?;
        out.flush().map_err(|error| error.to_string())?;
        Ok(!control.discarded())
    })?;
    if !kept {
        return Ok(None);
    }
    let thumb = load_thumb(&path).ok_or("The GIF was saved but can't be read back.")?;
    Ok(Some(Saved { path, thumb }))
}

pub fn read_png(path: &Path) -> Option<Pixmap> {
    Pixmap::load_png(path).ok()
}

pub fn first_frame(gif: impl Read) -> Option<Pixmap> {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    let mut decoder = options.read_info(gif).ok()?;
    let frame = decoder.read_next_frame().ok()??;
    let (width, height) = (u32::from(frame.width), u32::from(frame.height));
    (frame.buffer.len() == width as usize * height as usize * 4)
        .then(|| Pixmap::picture(width, height, frame.buffer.to_vec()))
}

pub fn load_thumb(path: &Path) -> Option<Thumb> {
    let picture = if is_gif(path) { first_frame(BufReader::new(File::open(path).ok()?)) } else { read_png(path) };
    picture.map(Thumb::new)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use chrono::{NaiveDate, NaiveDateTime};
    use tempfile::tempdir;

    use super::{is_gif, load_thumb, read_png, shoot};
    use crate::capture::fake::Fake;
    use crate::capture::{Capture, Target};

    fn noon() -> NaiveDateTime {
        let day = NaiveDate::from_ymd_opt(2030, 4, 5).expect("a real day");
        day.and_hms_opt(12, 0, 9).expect("a real time")
    }

    #[test]
    fn pictures_are_named_by_the_time_and_never_replace_each_other() {
        let folder = tempdir().expect("a folder is made");
        let fake = Fake::single();
        let displays = fake.displays();
        let first = shoot(&fake, &displays, Target::Display(1), folder.path(), noon()).expect("it saves");
        let second = shoot(&fake, &displays, Target::Window(11), folder.path(), noon()).expect("it saves");
        let name = |path: &Path| path.file_name().expect("it has a name").to_string_lossy().into_owned();
        assert_eq!(name(&first.path), "Screenshot 2030-04-05 at 12.00.09.png");
        assert_eq!(name(&second.path), "Screenshot 2030-04-05 at 12.00.09 (2).png");
        assert_eq!(fs::read_dir(folder.path()).expect("it lists").count(), 2, "nothing else is left behind");
        assert_eq!(read_png(&first.path), Some(fake.display(1).expect("a display is taken")));
        assert_eq!((first.thumb.width, first.thumb.height), (2880, 1800));
        assert_eq!((first.thumb.canvas.picture().width, first.thumb.canvas.picture().height), (640, 400));
    }

    #[test]
    fn a_saved_picture_says_how_dense_it_is() {
        let folder = tempdir().expect("a folder is made");
        let fake = Fake::single();
        let saved = shoot(&fake, &fake.displays(), Target::Display(1), folder.path(), noon()).expect("it saves");
        let bytes = fs::File::open(&saved.path).expect("it opens");
        let reader = png::Decoder::new(std::io::BufReader::new(bytes)).read_info().expect("it's a PNG");
        let dims = reader.info().pixel_dims.expect("it says");
        assert_eq!(dims.xppu, 5669, "144 dots an inch");
    }

    #[test]
    fn a_missing_folder_and_broken_files_are_told_not_crashed_on() {
        let folder = tempdir().expect("a folder is made");
        let fake = Fake::single();
        let gone = folder.path().join("gone");
        let told = shoot(&fake, &fake.displays(), Target::Display(1), &gone, noon()).err().expect("it fails");
        assert!(told.contains("isn't there"), "{told}");
        for name in ["broken.png", "broken.gif", "empty.GIF"] {
            let path = folder.path().join(name);
            fs::write(&path, if name.starts_with("empty") { &b""[..] } else { &b"GIF89a\x05"[..] }).expect("it writes");
            assert!(load_thumb(&path).is_none(), "{name}");
        }
        assert!(is_gif(Path::new("one.GIF")) && !is_gif(Path::new("one.png")));
    }
}
