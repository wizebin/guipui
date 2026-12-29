use std::f32::consts::TAU;

use guipui_sound::Clip;

const RATE: u32 = 44_100;
/// Five that sound well together in any order, as how much faster than the first each is.
pub const NOTES: [(&str, f32); 5] =
    [("C", 1.0), ("D", 9.0 / 8.0), ("E", 5.0 / 4.0), ("G", 3.0 / 2.0), ("A", 5.0 / 3.0)];

/// A string that has been plucked: a few waves at once, the higher ones gone sooner.
pub fn plucked() -> Clip {
    let moment = |at: u32| {
        let time = at as f32 / RATE as f32;
        let wave = |over: f32| (time * 261.6 * over * TAU).sin() * (-time * 3.5 * over).exp() / over;
        (wave(1.0) + wave(2.0) + wave(3.0)) * 0.3 * (time * 400.0).min(1.0)
    };
    Clip::new(RATE, (0..RATE * 3 / 2).map(moment))
}
