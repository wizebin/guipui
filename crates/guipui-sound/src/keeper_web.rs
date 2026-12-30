//! A page has no thread to wait on, and a browser looks after its own device.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Window, window};

use crate::device::Device;
use crate::mixer::{Shared, lock};

/// What a browser takes as someone using the page.
const PRESSES: [&str; 5] = ["pointerdown", "pointerup", "touchend", "click", "keydown"];

type Held = Rc<RefCell<Option<Device>>>;

/// A browser holds a page's sound back until the page is used, and forgets that it was asked. So it's asked again at each press.
struct Presses {
    page: Window,
    heard: Closure<dyn FnMut()>,
}

impl Presses {
    fn new(device: &Held) -> Option<Presses> {
        let page = window()?;
        let device = Rc::clone(device);
        let heard = Closure::<dyn FnMut()>::new(move || {
            device.borrow().iter().for_each(Device::ask_again);
        });
        for press in PRESSES {
            page.add_event_listener_with_callback_and_bool(press, heard.as_ref().unchecked_ref(), true).ok()?;
        }
        Some(Presses { page, heard })
    }
}

impl Drop for Presses {
    fn drop(&mut self) {
        for press in PRESSES {
            let heard = self.heard.as_ref().unchecked_ref();
            self.page.remove_event_listener_with_callback_and_bool(press, heard, true).ok();
        }
    }
}

pub struct Keeper {
    mixer: Shared,
    device: Held,
    _presses: Option<Presses>,
}

impl Keeper {
    pub fn new(mixer: Shared) -> Keeper {
        let device = Held::default();
        let presses = Presses::new(&device);
        Keeper { mixer, device, _presses: presses }
    }

    pub fn open(&self) {
        self.wake();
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
