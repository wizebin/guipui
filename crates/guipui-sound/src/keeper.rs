//! Has the device open for only as long as there's something to hear. One left open keeps a computer from sleeping.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::device::Device;
use crate::mixer::{Shared, lock};

const LOOKS: Duration = Duration::from_millis(250);
/// The next sound is often close behind, and a device that's still going plays it sooner.
const LINGERS: Duration = Duration::from_secs(3);
/// How long until it's tried again after there was nothing to play on.
const GIVES_UP: Duration = Duration::from_secs(5);

pub struct Keeper(Sender<()>);

impl Keeper {
    pub fn new(mixer: Shared) -> Keeper {
        let (wake, woken) = channel();
        let begun = thread::Builder::new().name("sound".to_owned()).spawn(move || keep(&mixer, &woken));
        if let Err(why) = begun {
            log::warn!("there'll be no sound: {why}");
        }
        Keeper(wake)
    }

    pub fn wake(&self) {
        self.0.send(()).ok();
    }
}

fn keep(mixer: &Shared, woken: &Receiver<()>) {
    let mut device: Option<Device> = None;
    let mut heard = Instant::now();
    let mut failed: Option<Instant> = None;
    loop {
        let (resting, silent) = {
            let mixer = lock(mixer);
            (mixer.resting, mixer.is_silent())
        };
        if !silent {
            heard = Instant::now();
        }
        device = device.filter(|device| !device.is_broken());
        let wanted = !resting && (!silent || heard.elapsed() < LINGERS);
        if !resting && !silent && device.is_none() && failed.is_none_or(|failed| failed.elapsed() > GIVES_UP) {
            match Device::open(mixer) {
                Ok(opened) => (device, failed) = (Some(opened), None),
                Err(why) => {
                    log::warn!("there's nothing to play sound on: {why}");
                    failed = Some(Instant::now());
                }
            }
        }
        match &mut device {
            Some(device) => device.play(wanted),
            None => lock(mixer).skip(),
        }
        let busy = device.as_ref().is_some_and(Device::is_playing) || (!resting && !silent);
        let told = if busy { woken.recv_timeout(LOOKS) } else { woken.recv().map_err(RecvTimeoutError::from) };
        if told == Err(RecvTimeoutError::Disconnected) {
            return;
        }
    }
}
