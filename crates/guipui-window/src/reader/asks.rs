use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, TreeUpdate};
use winit::window::WindowId;

use super::{Asked, Event};
use crate::Wake;
use crate::proxy::Proxy;

/// It can ask from any thread, and is answered from the event loop.
#[derive(Clone)]
pub struct Asks {
    window: WindowId,
    proxy: Proxy,
}

impl Asks {
    pub fn new(window: WindowId, proxy: Proxy) -> Asks {
        Asks { window, proxy }
    }

    fn ask(&self, asked: Asked) {
        self.proxy.send(Wake::Access(Event { window: self.window, asked })).ok();
    }
}

impl ActivationHandler for Asks {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.ask(Asked::Tree);
        None
    }
}

impl ActionHandler for Asks {
    fn do_action(&mut self, request: ActionRequest) {
        self.ask(Asked::Action(request));
    }
}

impl DeactivationHandler for Asks {
    fn deactivate_accessibility(&mut self) {
        self.ask(Asked::Stopped);
    }
}
