use std::sync::mpsc::{Receiver, Sender, channel};

use winit::event_loop::EventLoopProxy;

use crate::Wake;

/// Tells the event loop something from anywhere. winit only wakes it, and says nothing of why.
#[derive(Clone)]
pub struct Proxy {
    told: Sender<Wake>,
    event_loop: EventLoopProxy,
}

/// The event loop has gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone;

impl Proxy {
    pub fn new(event_loop: EventLoopProxy) -> (Proxy, Receiver<Wake>) {
        let (told, hears) = channel();
        (Proxy { told, event_loop }, hears)
    }

    pub fn send(&self, wake: Wake) -> Result<(), Gone> {
        self.told.send(wake).map_err(|_| Gone)?;
        self.event_loop.wake_up();
        Ok(())
    }
}
