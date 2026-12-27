use std::fmt::Display;
use std::io::Write;
use std::sync::Arc;

use gif::{DisposalMethod, Encoder, Frame, Repeat};

use crate::document::Document;
use crate::export::{Kind, Stopped, Watch, exported_size, picture};
use crate::raster::{CLEAR, straight};

const EFFORT: i32 = 10;
const SOLID: u8 = 128;

fn failed(error: impl Display) -> Stopped {
    Stopped::Failed(error.to_string())
}

/// GIFs count time in hundredths of a second, so each frame ends at the nearest one and no error builds up.
fn hundredths(tick: u64, rate: u16) -> u64 {
    (tick * 100 + u64::from(rate) / 2) / u64::from(rate)
}

/// Makes a GIF a frame at a time.
pub struct Maker<Out: Write> {
    encoder: Encoder<Out>,
    document: Arc<Document>,
    percent: u32,
    next: usize,
    tick: u64,
}

impl<Out: Write> Maker<Out> {
    pub fn new(document: Arc<Document>, percent: u32, out: Out) -> Result<Maker<Out>, Stopped> {
        let (width, height) = exported_size(&document, Kind::Gif, percent);
        let mut encoder = Encoder::new(out, width as u16, height as u16, &[]).map_err(failed)?;
        encoder.set_repeat(Repeat::Infinite).map_err(failed)?;
        Ok(Maker { encoder, document, percent, next: 0, tick: 0 })
    }

    /// Whether there was another frame to make.
    pub fn step(&mut self, watch: &Watch) -> Result<bool, Stopped> {
        let document = &self.document;
        let Some(shown) = document.frames.get(self.next) else { return Ok(false) };
        watch.reached(self.next as u64, document.frames.len() as u64)?;
        let [red, green, blue] = document.paper;
        let behind = if document.transparent { CLEAR } else { [red, green, blue, 255] };
        let flat = picture(document, self.next, self.percent, behind);
        // A pixel is either there or not: a GIF has nothing in between.
        let mut pixels: Vec<u8> = flat
            .pixels
            .iter()
            .flat_map(|pixel| {
                let [red, green, blue, alpha] = straight(*pixel);
                if alpha >= SOLID { [red, green, blue, 255] } else { CLEAR }
            })
            .collect();
        let mut frame = Frame::from_rgba_speed(flat.width as u16, flat.height as u16, &mut pixels, EFFORT);
        let end = self.tick + u64::from(shown.hold);
        frame.delay = (hundredths(end, document.rate) - hundredths(self.tick, document.rate)) as u16;
        frame.dispose = if document.transparent { DisposalMethod::Background } else { DisposalMethod::Keep };
        self.encoder.write_frame(&frame).map_err(failed)?;
        self.tick = end;
        self.next += 1;
        Ok(true)
    }

    pub fn finish(self) -> Result<Out, Stopped> {
        self.encoder.into_inner().map_err(failed)
    }
}
