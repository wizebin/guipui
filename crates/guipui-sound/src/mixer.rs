use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{Clip, Manner};

/// More than anybody could tell apart. The oldest gives way.
const MOST: usize = 64;
/// How long a change of loudness takes, so that it doesn't click.
pub const SOFT: f32 = 0.01;
/// How many of its samples a sound can go through in one of the device's. Past that there's nothing to hear.
const QUICKEST: f32 = 256.0;
/// Louder than this is pressed together, so that many sounds at once don't break up.
const PRESSED: f32 = 0.8;

struct Number(AtomicU32);

impl Number {
    fn new(value: f32) -> Number {
        Number(AtomicU32::new(value.to_bits()))
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }
}

/// What can be changed of a sound while it plays.
pub struct Control {
    volume: Number,
    takes: Number,
    speed: Number,
    stopped: AtomicBool,
    over: AtomicBool,
}

impl Control {
    pub fn fade(&self, volume: f32, seconds: f32) {
        self.takes.set(seconds.max(SOFT));
        self.volume.set(volume.max(0.0));
    }

    pub fn set_speed(&self, speed: f32) {
        self.speed.set(speed.max(0.0));
    }

    pub fn stop(&self, seconds: f32) {
        self.stopped.store(true, Ordering::Relaxed);
        self.fade(0.0, seconds);
    }

    pub fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }
}

enum Source {
    Clip { clip: Clip, at: usize, repeats: bool },
    Endless(Box<dyn Iterator<Item = f32> + Send>),
}

impl Source {
    fn next(&mut self) -> Option<[f32; 2]> {
        let moment = match self {
            Source::Clip { clip, at, repeats } => {
                if *repeats && *at >= clip.samples.len() {
                    *at = 0;
                }
                let moment = clip.samples.get(*at..*at + clip.channels)?;
                *at += clip.channels;
                Some([moment[0], moment[clip.channels - 1]])
            }
            Source::Endless(samples) => samples.next().map(|sample| [sample; 2]),
        };
        // One that's no number would silence everything else.
        moment.map(|moment| moment.map(|sample| if sample.is_finite() { sample } else { 0.0 }))
    }

    /// Over soon, so that nobody misses it.
    fn is_short(&self) -> bool {
        matches!(self, Source::Clip { repeats: false, .. })
    }
}

struct Voice {
    source: Source,
    rate: f32,
    /// The two samples it's between, and how far along it is from one to the other.
    between: [[f32; 2]; 2],
    along: f32,
    volume: f32,
    side: f32,
    control: Arc<Control>,
}

impl Voice {
    /// None once there's no more of it.
    fn next(&mut self, step: f32) -> Option<[f32; 2]> {
        self.along += step;
        while self.along >= 1.0 {
            self.along -= 1.0;
            self.between = [self.between[1], self.source.next()?];
        }
        let [from, to] = self.between;
        Some([0, 1].map(|side| from[side] + (to[side] - from[side]) * self.along))
    }
}

pub struct Mixer {
    voices: Vec<Voice>,
    volume: f32,
    wanted: f32,
    pub resting: bool,
    /// It's what the application is for, rather than something beside that.
    #[cfg_attr(not(target_os = "ios"), expect(dead_code))]
    pub media: bool,
}

pub type Shared = Arc<Mutex<Mixer>>;

pub fn lock(mixer: &Shared) -> MutexGuard<'_, Mixer> {
    mixer.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pressed(sample: f32) -> f32 {
    let over = sample.abs() - PRESSED;
    if over <= 0.0 { sample } else { sample.signum() * (PRESSED + (1.0 - PRESSED) * (over / (1.0 - PRESSED)).tanh()) }
}

impl Mixer {
    pub fn new(media: bool) -> Mixer {
        Mixer { voices: Vec::with_capacity(MOST), volume: 1.0, wanted: 1.0, resting: false, media }
    }

    fn add(&mut self, source: Source, rate: u32, manner: Manner) -> Arc<Control> {
        let control = Arc::new(Control {
            volume: Number::new(manner.volume.max(0.0)),
            takes: Number::new(SOFT),
            speed: Number::new(manner.speed.max(0.0)),
            stopped: AtomicBool::new(false),
            over: AtomicBool::new(false),
        });
        // Nobody wants to hear all at once what they missed.
        if self.resting && source.is_short() {
            control.over.store(true, Ordering::Relaxed);
            return control;
        }
        if self.voices.len() == MOST {
            let oldest = self.voices.iter().position(|voice| voice.source.is_short()).unwrap_or(0);
            self.voices.remove(oldest).control.over.store(true, Ordering::Relaxed);
        }
        self.voices.push(Voice {
            source,
            rate: rate as f32,
            between: [[0.0; 2]; 2],
            along: 1.0,
            volume: manner.volume.max(0.0),
            side: manner.side.clamp(-1.0, 1.0),
            control: control.clone(),
        });
        control
    }

    pub fn add_clip(&mut self, clip: &Clip, manner: Manner) -> Arc<Control> {
        self.add(Source::Clip { clip: clip.clone(), at: 0, repeats: manner.repeats }, clip.rate, manner)
    }

    pub fn add_endless(
        &mut self,
        samples: Box<dyn Iterator<Item = f32> + Send>,
        rate: u32,
        manner: Manner,
    ) -> Arc<Control> {
        self.add(Source::Endless(samples), rate, manner)
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.wanted = volume.max(0.0);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_silent(&self) -> bool {
        self.voices.is_empty()
    }

    /// Forgets what's short, for when there's nothing to play it on.
    pub fn skip(&mut self) {
        self.voices.retain(|voice| {
            let short = voice.source.is_short();
            voice.control.over.store(short, Ordering::Relaxed);
            !short
        });
    }

    /// The next moment, left and right.
    pub fn next(&mut self, rate: f32) -> [f32; 2] {
        let mut sum = [0.0; 2];
        let quickest = 1.0 / (rate * SOFT);
        self.volume += (self.wanted - self.volume).clamp(-quickest, quickest);
        self.voices.retain_mut(|voice| {
            let control = &voice.control;
            let change = 1.0 / (rate * control.takes.get());
            voice.volume += (control.volume.get() - voice.volume).clamp(-change, change);
            let faded = voice.volume <= 0.0 && control.stopped.load(Ordering::Relaxed);
            let step = (voice.rate / rate * control.speed.get()).min(QUICKEST);
            let sample = if faded { None } else { voice.next(step) };
            let Some([left, right]) = sample else {
                voice.control.over.store(true, Ordering::Relaxed);
                return false;
            };
            sum[0] += left * voice.volume * (1.0 - voice.side.max(0.0));
            sum[1] += right * voice.volume * (1.0 + voice.side.min(0.0));
            true
        });
        sum.map(|sample| pressed(sample * self.volume))
    }

    /// Fills what a device asks for, however many channels it has.
    pub fn fill(&mut self, channels: usize, rate: f32, samples: usize, mut put: impl FnMut(usize, f32)) {
        for frame in 0..samples / channels.max(1) {
            let [left, right] = self.next(rate);
            let first = frame * channels;
            if channels == 1 {
                put(first, (left + right) / 2.0);
                continue;
            }
            put(first, left);
            put(first + 1, right);
            (2..channels).for_each(|channel| put(first + channel, 0.0));
        }
    }
}
