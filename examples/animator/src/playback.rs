use std::time::Duration;

use web_time::Instant;

use crate::document::Document;

#[derive(Clone, Copy, Debug)]
pub struct Playback {
    pub started: Instant,
    from_tick: u64,
}

impl Playback {
    pub fn new(document: &Document, frame: usize, now: Instant) -> Playback {
        Playback { started: now, from_tick: document.first_tick(frame) }
    }

    pub fn frame(&self, document: &Document, looping: bool, now: Instant) -> Option<usize> {
        let passed = now.duration_since(self.started).as_secs_f64() * f64::from(document.rate);
        let tick = self.from_tick + passed as u64;
        let total = document.ticks();
        match looping {
            true => Some(document.frame_at_tick(tick % total)),
            false => (tick < total).then(|| document.frame_at_tick(tick)),
        }
    }
}

pub fn due(started: Instant, tick: u64, rate: u16) -> Instant {
    started + Duration::from_secs_f64(tick as f64 / f64::from(rate))
}
