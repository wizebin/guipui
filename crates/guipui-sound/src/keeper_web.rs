//! A page has no thread to wait on, and a browser looks after its own device.

use std::cell::RefCell;

use crate::device::Device;
use crate::mixer::{Shared, lock};

pub struct Keeper {
    mixer: Shared,
    device: RefCell<Option<Device>>,
}

impl Keeper {
    pub fn new(mixer: Shared) -> Keeper {
        Keeper { mixer, device: RefCell::new(None) }
    }

    pub fn wake(&self) {
        let resting = lock(&self.mixer).resting;
        let mut device = self.device.borrow_mut();
        if device.as_ref().is_none_or(Device::is_broken) && !resting {
            *device =
                Device::open(&self.mixer).map_err(|why| log::warn!("there's nothing to play sound on: {why}")).ok();
        }
        match &mut *device {
            Some(device) => device.play(!resting),
            None => lock(&self.mixer).skip(),
        }
    }
}
