use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;

use color_quant::NeuQuant;
use gif::{DisposalMethod, Encoder, EncodingError, Frame, Repeat};
use guipui::paint::image::Pixmap;

const COLORS: usize = 255;
const CLEAR: u8 = 255;
const KEPT: usize = 80;
const SAMPLING: i32 = 10;
const LEAST_DELAY: u64 = 2;

type Rgb = [u8; 3];

struct Waiting {
    frame: Frame<'static>,
    since: u64,
}

pub struct GifFile<W: Write> {
    encoder: Encoder<W>,
    size: (u16, u16),
    before: Option<Vec<u8>>,
    waiting: Option<Waiting>,
    frames: u32,
}

fn hundredths(at: Duration) -> u64 {
    ((at.as_millis() + 5) / 10) as u64
}

impl<W: Write> GifFile<W> {
    pub fn new(out: W, width: u32, height: u32) -> Result<GifFile<W>, EncodingError> {
        let side = |length: u32| {
            u16::try_from(length).map_err(|_| std::io::Error::other("a GIF can't be wider or taller than 65535 pixels"))
        };
        let size = (side(width)?, side(height)?);
        let mut encoder = Encoder::new(out, size.0, size.1, &[])?;
        encoder.set_repeat(Repeat::Infinite)?;
        Ok(GifFile { encoder, size, before: None, waiting: None, frames: 0 })
    }

    pub fn push(&mut self, picture: &Pixmap, at: Duration) -> Result<(), EncodingError> {
        if (picture.width, picture.height) != (u32::from(self.size.0), u32::from(self.size.1)) {
            return Ok(());
        }
        let Some(frame) = changed(self.before.as_deref(), picture) else { return Ok(()) };
        let since = if self.waiting.is_some() { hundredths(at) } else { 0 };
        self.flush(since)?;
        self.waiting = Some(Waiting { frame, since });
        self.before = Some(picture.data.clone());
        Ok(())
    }

    fn flush(&mut self, until: u64) -> Result<(), EncodingError> {
        let Some(Waiting { mut frame, since }) = self.waiting.take() else { return Ok(()) };
        frame.delay = u16::try_from(until.saturating_sub(since).max(LEAST_DELAY)).unwrap_or(u16::MAX);
        self.frames += 1;
        self.encoder.write_frame(&frame)
    }

    pub fn finish(mut self, end: Duration) -> Result<(W, u32), EncodingError> {
        self.flush(hundredths(end))?;
        Ok((self.encoder.into_inner()?, self.frames))
    }
}

struct Palette {
    colors: Vec<u8>,
    places: HashMap<Rgb, u8>,
}

fn palette(pixels: &[Rgb]) -> Palette {
    let mut counts: HashMap<Rgb, u32> = HashMap::new();
    for pixel in pixels {
        *counts.entry(*pixel).or_default() += 1;
    }
    let mut common: Vec<(Rgb, u32)> = counts.iter().map(|(color, count)| (*color, *count)).collect();
    common.sort_unstable_by(|first, second| second.1.cmp(&first.1).then(first.0.cmp(&second.0)));
    let exact = if common.len() <= COLORS { common.len() } else { KEPT };
    let mut colors: Vec<u8> = common[..exact].iter().flat_map(|(color, _)| *color).collect();
    let mut places: HashMap<Rgb, u8> =
        common[..exact].iter().enumerate().map(|(place, (color, _))| (*color, place as u8)).collect();
    if exact < common.len() {
        let rest: Vec<u8> = pixels
            .iter()
            .filter(|pixel| !places.contains_key(*pixel))
            .flat_map(|[red, green, blue]| [*red, *green, *blue, 255])
            .collect();
        let trained = NeuQuant::new(SAMPLING, COLORS - exact, &rest);
        colors.extend(trained.color_map_rgb());
        for (color, _) in &common[exact..] {
            let [red, green, blue] = *color;
            places.insert(*color, (exact + trained.index_of(&[red, green, blue, 255])) as u8);
        }
    }
    colors.resize((COLORS + 1) * 3, 0);
    Palette { colors, places }
}

fn changed(before: Option<&[u8]>, picture: &Pixmap) -> Option<Frame<'static>> {
    let width = picture.width as usize;
    let now = picture.data.as_chunks::<4>().0;
    let then = before.map(|before| before.as_chunks::<4>().0);
    let differs = |index: usize| then.is_none_or(|then| then[index][..3] != now[index][..3]);
    let (mut left, mut right, mut top, mut bottom) = (width, 0, usize::MAX, 0);
    for index in (0..now.len()).filter(|index| differs(*index)) {
        let (x, y) = (index % width, index / width);
        (left, right) = (left.min(x), right.max(x + 1));
        (top, bottom) = (top.min(y), bottom.max(y + 1));
    }
    if right == 0 {
        return None;
    }
    let part = || (top..bottom).flat_map(move |y| (left..right).map(move |x| y * width + x));
    let rgb = |index: usize| [now[index][0], now[index][1], now[index][2]];
    let pixels: Vec<Rgb> = part().filter(|index| differs(*index)).map(rgb).collect();
    let Palette { colors, places } = palette(&pixels);
    let buffer: Vec<u8> = part().map(|index| if differs(index) { places[&rgb(index)] } else { CLEAR }).collect();
    Some(Frame {
        delay: 0,
        dispose: DisposalMethod::Keep,
        transparent: before.map(|_| CLEAR),
        left: left as u16,
        top: top as u16,
        width: (right - left) as u16,
        height: (bottom - top) as u16,
        palette: Some(colors),
        buffer: buffer.into(),
        ..Frame::default()
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gif::{ColorOutput, DecodeOptions};
    use guipui::paint::image::Pixmap;

    use super::GifFile;

    struct Read {
        delays: Vec<u16>,
        sizes: Vec<(u16, u16)>,
        last: Vec<u8>,
    }

    fn read(bytes: &[u8]) -> Read {
        let mut options = DecodeOptions::new();
        options.set_color_output(ColorOutput::RGBA);
        let mut decoder = options.read_info(bytes).expect("it's a GIF");
        let wide = usize::from(decoder.width());
        let mut screen = vec![0; wide * usize::from(decoder.height()) * 4];
        let mut read = Read { delays: Vec::new(), sizes: Vec::new(), last: Vec::new() };
        while let Some(frame) = decoder.read_next_frame().expect("the frame reads") {
            read.delays.push(frame.delay);
            read.sizes.push((frame.width, frame.height));
            for (index, pixel) in frame.buffer.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (index % usize::from(frame.width), index / usize::from(frame.width));
                let at = ((y + usize::from(frame.top)) * wide + x + usize::from(frame.left)) * 4;
                if pixel[3] > 0 {
                    screen[at..at + 4].copy_from_slice(pixel);
                }
            }
        }
        read.last = screen;
        read
    }

    fn filled(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> Pixmap {
        let pixel = |index: u32| {
            let [red, green, blue] = color(index % width, index / width);
            [red, green, blue, 255]
        };
        Pixmap::picture(width, height, (0..width * height).flat_map(pixel).collect())
    }

    #[test]
    fn frames_hold_what_changed_for_as_long_as_it_showed() {
        let plain = filled(40, 30, |_, _| [10, 20, 30]);
        let dotted =
            filled(40, 30, |x, y| if (x, y) == (7, 9) || (x, y) == (9, 10) { [250, 0, 0] } else { [10, 20, 30] });
        let mut file = GifFile::new(Vec::new(), 40, 30).expect("it starts");
        file.push(&plain, Duration::from_millis(3)).expect("a frame is written");
        file.push(&plain, Duration::from_millis(100)).expect("a frame is written");
        file.push(&dotted, Duration::from_millis(200)).expect("a frame is written");
        file.push(&dotted, Duration::from_millis(300)).expect("a frame is written");
        let (bytes, frames) = file.finish(Duration::from_millis(1000)).expect("it ends");
        let read = read(&bytes);
        assert_eq!(frames, 2);
        assert_eq!(read.delays, [20, 80], "together as long as the recording");
        assert_eq!(read.sizes, [(40, 30), (3, 2)]);
        assert_eq!(read.last, dotted.data);
    }

    #[test]
    fn thirds_of_a_second_do_not_drift() {
        let mut file = GifFile::new(Vec::new(), 4, 4).expect("it starts");
        for step in 0..30_u32 {
            let picture = filled(4, 4, |_, _| [step as u8 * 8, 0, 0]);
            file.push(&picture, Duration::from_secs(1) * step / 30).expect("a frame is written");
        }
        let (bytes, _) = file.finish(Duration::from_secs(1)).expect("it ends");
        assert_eq!(read(&bytes).delays.iter().sum::<u16>(), 100);
    }

    #[test]
    fn many_colours_stay_close_and_the_commonest_exact() {
        let backdrop = [38, 42, 57];
        let busy = filled(200, 160, |x, y| {
            if y < 80 { backdrop } else { [(x * 255 / 200) as u8, (y * 255 / 160) as u8, ((x + y) % 256) as u8] }
        });
        let mut file = GifFile::new(Vec::new(), 200, 160).expect("it starts");
        file.push(&busy, Duration::ZERO).expect("a frame is written");
        let (bytes, _) = file.finish(Duration::from_millis(500)).expect("it ends");
        let shown = read(&bytes).last;
        assert_eq!(shown[..3], backdrop);
        let apart: u64 = shown.iter().zip(&busy.data).map(|(mine, theirs)| u64::from(mine.abs_diff(*theirs))).sum();
        let mean = apart as f32 / (200.0 * 80.0 * 3.0);
        assert!(mean < 9.0, "colours are {mean} levels out on average");
    }

    #[test]
    fn a_frame_of_another_size_or_an_area_too_big_is_refused() {
        let mut file = GifFile::new(Vec::new(), 4, 4).expect("it starts");
        file.push(&filled(5, 4, |_, _| [0; 3]), Duration::ZERO).expect("it's ignored");
        assert_eq!(file.finish(Duration::ZERO).expect("it ends").1, 0);
        assert!(GifFile::new(Vec::new(), 70_000, 4).is_err());
    }
}
