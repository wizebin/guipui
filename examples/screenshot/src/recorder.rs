use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;

use guipui::paint::image::Pixmap;
use web_time::Instant;

use crate::capture::Capture;
use crate::display::PixelRect;
use crate::gif_file::GifFile;
use crate::picture::stretch;

/// Frames taken and not yet written. When it's full the recording waits, so slow writing lowers the frame rate and
/// never fills the memory.
const QUEUE: usize = 6;
const REPORT_EVERY: Duration = Duration::from_millis(100);
const LONGEST_NAP: Duration = Duration::from_millis(20);

const GOING: u8 = 0;
const STOPPED: u8 = 1;
const DISCARDED: u8 = 2;

#[derive(Clone, Debug, Default)]
pub struct Control(Arc<AtomicU8>);

impl Control {
    pub fn stop(&self) {
        self.0.store(STOPPED, Ordering::Relaxed);
    }

    pub fn discard(&self) {
        self.0.store(DISCARDED, Ordering::Relaxed);
    }

    pub fn discarded(&self) -> bool {
        self.0.load(Ordering::Relaxed) == DISCARDED
    }

    fn going(&self) -> bool {
        self.0.load(Ordering::Relaxed) == GOING
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub display: u32,
    pub area: PixelRect,
    pub scale: f32,
    pub fps: u32,
    pub limit: Duration,
    pub full: bool,
}

impl Plan {
    pub fn size(&self) -> (u32, u32) {
        let side = |length: u32| {
            if self.full { length } else { ((length as f32 / self.scale).round() as u32).max(1) }
        };
        (side(self.area.width), side(self.area.height))
    }
}

pub fn record<Out: Write + Send>(
    capture: &dyn Capture,
    plan: &Plan,
    out: Out,
    control: &Control,
    progress: &dyn Fn(Duration),
) -> Result<Out, String> {
    let (width, height) = plan.size();
    let mut file = GifFile::new(out, width, height).map_err(|error| error.to_string())?;
    let every = Duration::from_secs(1) / plan.fps.max(1);
    let (sender, receiver) = sync_channel::<(Pixmap, Duration)>(QUEUE);
    thread::scope(|scope| {
        let writing = scope.spawn(move || {
            for (picture, at) in receiver {
                file.push(&stretch(picture, width, height), at)?;
            }
            Ok::<GifFile<Out>, gif::EncodingError>(file)
        });
        let start = Instant::now();
        let mut due = Duration::ZERO;
        let mut reported = Duration::ZERO;
        let mut fault = None;
        while control.going() && start.elapsed() < plan.limit {
            let now = start.elapsed();
            if now >= reported + REPORT_EVERY {
                reported = now;
                progress(now);
            }
            if now < due {
                thread::sleep((due - now).min(LONGEST_NAP));
                continue;
            }
            match capture.area(plan.display, &plan.area) {
                Ok(picture) => {
                    if sender.send((picture, now)).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    fault = Some(error.to_string());
                    break;
                }
            }
            due = (due + every).max(start.elapsed().saturating_sub(every));
        }
        let end = start.elapsed().min(plan.limit);
        drop(sender);
        let file = writing.join().map_err(|_| "the GIF couldn't be written".to_owned())?;
        let (out, frames) = file.and_then(|file| file.finish(end)).map_err(|error| error.to_string())?;
        // What was recorded before a fault is still worth keeping.
        match fault {
            Some(fault) if frames == 0 => Err(fault),
            _ => Ok(out),
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::Duration;

    use gif::DecodeOptions;

    use super::{Control, Plan, record};
    use crate::capture::Capture;
    use crate::capture::fake::Fake;
    use crate::display::PixelRect;

    fn plan(limit: Duration, full: bool) -> Plan {
        let area = PixelRect { x: 100, y: 100, width: 120, height: 80 };
        Plan { display: 1, area, scale: 2.0, fps: 20, limit, full }
    }

    #[test]
    fn it_stops_at_the_limit_and_lasts_that_long() {
        let seen = Cell::new(Duration::ZERO);
        let limit = Duration::from_millis(400);
        let fake = Fake::single().moving();
        fake.display(1).expect("it's drawn before it's timed");
        let bytes = record(&fake, &plan(limit, false), Vec::new(), &Control::default(), &|at| seen.set(at))
            .expect("it records");
        let mut decoder = DecodeOptions::new().read_info(&bytes[..]).expect("it's a GIF");
        assert_eq!((decoder.width(), decoder.height()), (60, 40));
        let (mut frames, mut length) = (0, 0);
        while let Some(frame) = decoder.read_next_frame().expect("the frame reads") {
            frames += 1;
            length += frame.delay;
        }
        assert!((2..=9).contains(&frames), "{frames} frames at 20 a second");
        assert_eq!(length, 40);
        assert!(seen.get() > Duration::ZERO, "and says how far it has got");
    }

    #[test]
    fn stopping_ends_it_and_a_lost_display_is_reported() {
        let control = Control::default();
        control.stop();
        let long = Duration::from_secs(60);
        assert!(record(&Fake::single(), &plan(long, true), Vec::new(), &control, &|_| {}).is_ok());
        let gone = Plan { display: 9, ..plan(long, true) };
        assert!(record(&Fake::single(), &gone, Vec::new(), &Control::default(), &|_| {}).is_err());
    }
}
