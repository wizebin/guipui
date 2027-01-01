//! Sounds for an application: short ones, and music or anything else that's made as it's heard. They're given as
//! samples from -1 to 1, or read from a WAV, or from an OGG with the feature `ogg`.
//!
//! ```no_run
//! use guipui_sound::{Clip, Manner, Sounds};
//!
//! let sounds = Sounds::new();
//! let beep = Clip::new(44_100, (0..8000).map(|at| (at as f32 * 0.06).sin() * 0.4));
//! sounds.play(&beep);
//! sounds.play_as(&beep, Manner { speed: 1.5, side: -0.5, ..Manner::default() });
//! ```
//!
//! On an iPhone it's quiet when the phone is, and plays beside music from elsewhere, unless it's made with
//! `Sounds::for_media`. A page can only be heard once
//! something on it has been pressed.

mod device;
#[cfg_attr(target_arch = "wasm32", path = "keeper_web.rs")]
mod keeper;
mod mixer;
pub mod read;

use std::sync::{Arc, Mutex};

use crate::keeper::Keeper;
use crate::mixer::{Control, Mixer, SOFT, Shared, lock};
use crate::read::Unreadable;

/// A short sound, kept in memory and cheap to clone.
#[derive(Clone)]
pub struct Clip {
    samples: Arc<[f32]>,
    rate: u32,
    /// One, or left and right by turns.
    channels: usize,
}

impl Clip {
    /// One channel, with `rate` samples a second.
    pub fn new(rate: u32, samples: impl IntoIterator<Item = f32>) -> Clip {
        Clip { samples: samples.into_iter().collect(), rate, channels: 1 }
    }

    /// Left and right.
    pub fn stereo(rate: u32, samples: impl IntoIterator<Item = [f32; 2]>) -> Clip {
        Clip { samples: samples.into_iter().flatten().collect(), rate, channels: 2 }
    }

    /// A WAV, or an OGG with the feature `ogg`, as from `include_bytes!`. It's unpacked at once: a minute of music in two
    /// channels takes about 20 MB. One that can't be read is silent, and the log says why.
    pub fn read(bytes: &[u8]) -> Clip {
        Clip::try_read(bytes).unwrap_or_else(|why| {
            log::error!("A sound isn't heard, as {why}.");
            Clip::new(44_100, [])
        })
    }

    pub fn try_read(bytes: &[u8]) -> Result<Clip, Unreadable> {
        read::read(bytes)
    }

    pub fn seconds(&self) -> f32 {
        (self.samples.len() / self.channels) as f32 / self.rate as f32
    }
}

/// How a sound is played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    pub volume: f32,
    /// Twice is an octave higher, and over in half the time.
    pub speed: f32,
    /// From -1, all on the left, to 1.
    pub side: f32,
    /// Begins again whenever it ends, as music does, until it's told to `stop`.
    pub repeats: bool,
}

impl Default for Manner {
    fn default() -> Manner {
        Manner { volume: 1.0, speed: 1.0, side: 0.0, repeats: false }
    }
}

/// A sound that has begun. It goes on without this being kept.
pub struct Playing(Arc<Control>);

impl Playing {
    pub fn set_volume(&self, volume: f32) {
        self.0.fade(volume, SOFT);
    }

    /// Gets to this volume, a whole one of which takes so many seconds.
    pub fn fade(&self, volume: f32, seconds: f32) {
        self.0.fade(volume, seconds);
    }

    pub fn set_speed(&self, speed: f32) {
        self.0.set_speed(speed);
    }

    /// Ends it for good, fading as `fade` does.
    pub fn stop(&self, seconds: f32) {
        self.0.stop(seconds);
    }

    pub fn is_over(&self) -> bool {
        self.0.is_over()
    }
}

/// Everything an application plays. One is enough, and it ends all of them when dropped.
pub struct Sounds {
    mixer: Shared,
    keeper: Option<Keeper>,
}

impl Default for Sounds {
    fn default() -> Sounds {
        Sounds::new()
    }
}

impl Sounds {
    /// For what goes with an application, such as a game's music. The device is opened when there's first something to
    /// play, and away from this thread.
    pub fn new() -> Sounds {
        Sounds::made(false)
    }

    /// For what somebody opens an application to hear, such as music or a book read aloud. An iPhone plays it even when
    /// silenced, and stops what other applications play. With `audio` among the `UIBackgroundModes` of `Info.plist`
    /// it goes on once the phone is locked too.
    pub fn for_media() -> Sounds {
        Sounds::made(true)
    }

    fn made(media: bool) -> Sounds {
        let mixer = Arc::new(Mutex::new(Mixer::new(media)));
        Sounds { keeper: Some(Keeper::new(mixer.clone())), mixer }
    }

    /// Never heard, for tests. `take` gives what would have been.
    pub fn unheard() -> Sounds {
        Sounds { mixer: Arc::new(Mutex::new(Mixer::new(false))), keeper: None }
    }

    /// Opens the device before there's anything to play, so that the first sound is heard sooner. In a page that takes about
    /// a tenth of a second, and the page stands still meanwhile, so do it as the application opens rather than in the
    /// middle of a game.
    pub fn open(&self) {
        if let Some(keeper) = &self.keeper {
            keeper.open();
        }
    }

    /// The next so many moments of an `unheard` one, left and right.
    pub fn take(&self, rate: u32, count: usize) -> Vec<[f32; 2]> {
        let mut mixer = lock(&self.mixer);
        (0..count).map(|_| mixer.next(rate as f32)).collect()
    }

    fn wake(&self) {
        if let Some(keeper) = &self.keeper {
            keeper.wake();
        }
    }

    pub fn play(&self, clip: &Clip) -> Playing {
        self.play_as(clip, Manner::default())
    }

    pub fn play_as(&self, clip: &Clip, manner: Manner) -> Playing {
        let control = lock(&self.mixer).add_clip(clip, manner);
        self.wake();
        Playing(control)
    }

    /// Plays samples as they're made, until there are no more. They're asked for in time to be heard, on a thread that
    /// can't wait, so making them has to be quick: no files, no locks held elsewhere.
    pub fn stream<Samples>(&self, rate: u32, samples: Samples, manner: Manner) -> Playing
    where
        Samples: Iterator<Item = f32> + Send + 'static,
    {
        let control = lock(&self.mixer).add_endless(Box::new(samples), rate, manner);
        self.wake();
        Playing(control)
    }

    /// Of everything together, as in an application's settings.
    pub fn set_volume(&self, volume: f32) {
        lock(&self.mixer).set_volume(volume);
    }

    /// Holds everything where it is until told otherwise, as while the application is out of sight. What's short and
    /// would have begun meanwhile is never heard.
    pub fn rest(&self, resting: bool) {
        lock(&self.mixer).resting = resting;
        self.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::{Clip, Manner, Sounds};

    const RATE: u32 = 1000;

    fn steady(count: usize) -> Clip {
        Clip::new(RATE, vec![0.5; count])
    }

    fn loud(taken: &[[f32; 2]]) -> usize {
        taken.iter().filter(|[left, right]| left.abs() + right.abs() > 0.001).count()
    }

    #[test]
    fn a_clip_is_heard_once_and_is_over() {
        let sounds = Sounds::unheard();
        let playing = sounds.play(&steady(100));
        let taken = sounds.take(RATE, 300);
        assert!((99..=101).contains(&loud(&taken)), "{}", loud(&taken));
        assert!(playing.is_over() && taken[50] == [0.5, 0.5]);
    }

    #[test]
    fn it_lasts_as_long_whatever_the_device_and_less_when_faster() {
        let lasts = |rate: u32, speed: f32| {
            let sounds = Sounds::unheard();
            sounds.play_as(&steady(100), Manner { speed, ..Manner::default() });
            loud(&sounds.take(rate, 1000)) as f32 / rate as f32
        };
        for (rate, speed, seconds) in [(1000, 1.0, 0.1), (3000, 1.0, 0.1), (700, 1.0, 0.1), (1000, 2.0, 0.05)] {
            assert!((lasts(rate, speed) - seconds).abs() < 0.004, "{rate} {speed} {}", lasts(rate, speed));
        }
    }

    #[test]
    fn a_side_is_louder_and_many_at_once_dont_break_up() {
        let sounds = Sounds::unheard();
        sounds.play_as(&steady(50), Manner { side: -1.0, ..Manner::default() });
        assert_eq!(sounds.take(RATE, 20)[10], [0.5, 0.0]);
        (0..90).for_each(|_| drop(sounds.play(&steady(50))));
        assert!(sounds.take(RATE, 100).iter().flatten().all(|sample| sample.abs() <= 1.0));
    }

    #[test]
    fn an_endless_one_fades_without_a_jump_and_stops() {
        let sounds = Sounds::unheard();
        let playing = sounds.stream(RATE, std::iter::repeat(0.5), Manner::default());
        sounds.take(RATE, 5000);
        assert!(!playing.is_over());
        playing.fade(0.2, 1.0);
        let taken = sounds.take(RATE, 2000);
        assert!(taken.windows(2).all(|pair| (pair[0][0] - pair[1][0]).abs() < 0.001));
        assert!((taken[1999][0] - 0.1).abs() < 0.001);
        playing.stop(0.1);
        sounds.take(RATE, 200);
        assert!(playing.is_over());
    }

    #[test]
    fn what_begins_while_resting_is_never_heard_and_music_goes_on_after() {
        let sounds = Sounds::unheard();
        sounds.rest(true);
        assert!(sounds.play(&steady(50)).is_over());
        let music = sounds.stream(RATE, std::iter::repeat(0.5), Manner::default());
        sounds.rest(false);
        assert_eq!((sounds.take(RATE, 30)[29], music.is_over()), ([0.5, 0.5], false));
    }

    #[test]
    fn what_repeats_has_no_gap_and_goes_on_after_a_rest() {
        let sounds = Sounds::unheard();
        sounds.rest(true);
        let music = sounds.play_as(&steady(40), Manner { repeats: true, ..Manner::default() });
        let nothing = sounds.play_as(&steady(0), Manner { repeats: true, ..Manner::default() });
        sounds.rest(false);
        assert!(sounds.take(RATE, 500)[1..].iter().all(|taken| *taken == [0.5, 0.5]));
        assert!(!music.is_over() && nothing.is_over());
        music.stop(0.01);
        sounds.take(RATE, 50);
        assert!(music.is_over());
    }

    #[test]
    fn everything_gets_quieter_together() {
        let sounds = Sounds::unheard();
        sounds.stream(RATE, std::iter::repeat(0.5), Manner::default());
        sounds.set_volume(0.5);
        assert_eq!(sounds.take(RATE, 100)[99], [0.25, 0.25]);
    }
}
