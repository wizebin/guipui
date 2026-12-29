use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Error, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig, default_host};

#[cfg(target_os = "ios")]
use objc2_avf_audio::{AVAudioSession, AVAudioSessionCategoryAmbient, AVAudioSessionCategoryPlayback};

use crate::mixer::{Shared, lock};

/// What plays the mixer aloud.
pub struct Device {
    stream: Stream,
    playing: bool,
    /// It has been unplugged, or something as bad.
    broken: Arc<AtomicBool>,
}

/// The system decides by this whether it's heard while the phone is silenced or locked, and beside what else.
#[cfg(target_os = "ios")]
fn say_what_for(media: bool) {
    // SAFETY: these are the system's own, and only looked at.
    let kind = unsafe { if media { AVAudioSessionCategoryPlayback } else { AVAudioSessionCategoryAmbient } };
    // SAFETY: as above.
    let said = kind.map(|kind| unsafe { AVAudioSession::sharedInstance().setCategory_error(kind) });
    if let Some(Err(why)) = said {
        log::warn!("the system couldn't be told what the sound is for: {why}");
    }
}

fn open_as<Sample: SizedSample + FromSample<f32>>(
    mixer: Shared,
    config: StreamConfig,
    broken: Arc<AtomicBool>,
) -> Result<Stream, Error> {
    let device = default_host().default_output_device().ok_or_else(|| Error::new(ErrorKind::DeviceNotAvailable))?;
    let (channels, rate) = (usize::from(config.channels), config.sample_rate as f32);
    let play = move |given: &mut [Sample], _: &_| {
        let count = given.len();
        lock(&mixer).fill(channels, rate, count, |place, sample| given[place] = Sample::from_sample(sample));
    };
    let failed = move |why: Error| match why.kind() {
        ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {}
        _ => {
            log::warn!("sound stopped: {why}");
            broken.store(true, Ordering::Relaxed);
        }
    };
    device.build_output_stream(config, play, failed, None)
}

impl Device {
    pub fn open(mixer: &Shared) -> Result<Device, Error> {
        #[cfg(target_os = "ios")]
        say_what_for(lock(mixer).media);
        let device = default_host().default_output_device().ok_or_else(|| Error::new(ErrorKind::DeviceNotAvailable))?;
        let supported = device.default_output_config()?;
        let (format, config) = (supported.sample_format(), supported.config());
        let broken = Arc::new(AtomicBool::new(false));
        let (mixer, told) = (mixer.clone(), broken.clone());
        let stream = match format {
            SampleFormat::I16 => open_as::<i16>(mixer, config, told),
            SampleFormat::U16 => open_as::<u16>(mixer, config, told),
            SampleFormat::I32 => open_as::<i32>(mixer, config, told),
            _ => open_as::<f32>(mixer, config, told),
        }?;
        Ok(Device { stream, playing: false, broken })
    }

    pub fn is_broken(&self) -> bool {
        self.broken.load(Ordering::Relaxed)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    #[cfg(target_arch = "wasm32")]
    pub fn ask_again(&self) {
        if self.playing
            && let Err(why) = self.stream.play()
        {
            log::warn!("sound couldn't be started: {why}");
        }
    }

    pub fn play(&mut self, playing: bool) {
        if self.playing == playing {
            return;
        }
        self.playing = playing;
        let done = if playing { self.stream.play() } else { self.stream.pause() };
        if let Err(why) = done {
            log::warn!("sound couldn't be started or stopped: {why}");
            self.broken.store(playing, Ordering::Relaxed);
        }
    }
}
