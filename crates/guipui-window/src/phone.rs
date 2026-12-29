//! What a phone has that a desk doesn't: edges the system keeps for itself, a keyboard on the screen, and being left and
//! come back to.

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "ios")]
pub(crate) mod clock;
#[cfg(target_os = "ios")]
pub(crate) mod ios;
#[cfg(target_os = "ios")]
pub(crate) mod layer;
mod mirror;
#[cfg(target_os = "ios")]
pub(crate) mod native;
#[cfg(target_os = "ios")]
pub(crate) mod reader;
#[cfg(any(target_os = "ios", target_os = "android"))]
pub(crate) mod views;

use std::fmt::Display;

use guipui::paint::Color;

/// What the interface is written in without fonts of its own.
pub const INTER: &[u8] = include_bytes!("../fonts/Inter.ttf");

/// Whether black shows on it better than white.
pub(crate) fn is_light(color: Color) -> bool {
    let [red, green, blue] = [color.red, color.green, color.blue].map(|part| part.powf(2.2));
    0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.18
}

/// Runs what `phone_main` was given.
#[doc(hidden)]
pub fn run<Problem: Display>(main: impl FnOnce() -> Result<(), Problem>) {
    crate::logger::stand_in();
    if let Err(why) = main() {
        log::error!("{why}");
    }
}

#[cfg(test)]
mod tests {
    use guipui::paint::Color;

    use super::is_light;

    #[test]
    fn a_clock_shows_on_what_its_over() {
        assert!(is_light(Color::WHITE) && is_light(Color::hex(0xf5_a623)));
        assert!(!is_light(Color::BLACK) && !is_light(Color::hex(0x7c_3aed)));
    }
}
