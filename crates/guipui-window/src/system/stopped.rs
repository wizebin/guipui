//! Closes the application as it's asked to stop, by `kill` or by the system.

use std::io;
use std::thread;

use signal_hook::consts::SIGTERM;
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;

use crate::proxy::Proxy;
use crate::{Request, Wake};

/// The second time, it hasn't managed to close, and is ended.
pub fn listen(proxy: Proxy) -> io::Result<()> {
    let mut signals = Signals::new([SIGTERM])?;
    thread::Builder::new().name("guipui signals".to_owned()).spawn(move || {
        let mut asked = false;
        for signal in signals.forever() {
            if asked || proxy.send(Wake::Do(Request::Close)).is_err() {
                emulate_default_handler(signal).ok();
            }
            asked = true;
        }
    })?;
    Ok(())
}
