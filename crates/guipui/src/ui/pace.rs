//! How fast a finger is going, from where it has been in the last moments.

const REMEMBERS: f64 = 0.08;
/// A finger that hasn't moved for this long has stopped.
const STOPPED: f64 = 0.05;
const USUAL_FRAME: f64 = 1.0 / 60.0;
const KEPT: usize = 24;

#[derive(Clone, Copy)]
pub struct Pace {
    /// When, and how far it had gone by then. The newest is last.
    seen: [(f64, f32); KEPT],
    gone: f32,
}

impl Pace {
    pub fn new(now: f64) -> Pace {
        Pace { seen: [(now, 0.0); KEPT], gone: 0.0 }
    }

    pub fn went(&mut self, by: f32) {
        self.gone += by;
    }

    pub fn frame(&mut self, now: f64) {
        self.seen.rotate_left(1);
        self.seen[KEPT - 1] = (now, self.gone);
    }

    /// In points a second.
    pub fn speed(&self, now: f64) -> f32 {
        let (last, told) = self.seen[KEPT - 1];
        // Moved since the last frame, which can be all of a quick flick.
        let since = if self.gone == told { 0.0 } else { (last - self.seen[KEPT - 2].0).clamp(0.001, USUAL_FRAME) };
        let since = if since > 0.0 && last == self.seen[0].0 { USUAL_FRAME } else { since };
        let arrived = self.seen.iter().find(|(_, gone)| *gone == self.gone).map_or(now, |(at, _)| *at);
        if since == 0.0 && now - arrived > STOPPED {
            return 0.0;
        }
        let Some((from, gone)) = self.seen.iter().find(|(at, _)| now - at <= REMEMBERS) else {
            return (self.gone - told) / USUAL_FRAME as f32;
        };
        let took = now - from + since;
        if took <= 0.0 { 0.0 } else { ((self.gone - gone) as f64 / took) as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::Pace;

    fn dragged(steps: &[f32], frame: f64) -> (Pace, f64) {
        let (mut pace, mut now) = (Pace::new(0.0), 0.0);
        for step in steps {
            pace.went(*step);
            now += frame;
            pace.frame(now);
        }
        (pace, now)
    }

    #[test]
    fn a_frame_with_no_news_of_the_finger_costs_it_no_speed() {
        let steady = dragged(&[10.0; 20], 1.0 / 120.0);
        let uneven = dragged(&[20.0, 0.0].repeat(10), 1.0 / 120.0);
        for (pace, now) in [steady, uneven] {
            let speed = pace.speed(now);
            assert!((speed - 1200.0).abs() < 150.0, "{speed}");
        }
    }

    #[test]
    fn a_finger_that_stopped_has_none() {
        let (mut pace, now) = dragged(&[10.0; 10], 1.0 / 60.0);
        pace.frame(now + 0.06);
        assert_eq!(pace.speed(now + 0.06), 0.0);
        assert_eq!(dragged(&[10.0; 10], 1.0 / 60.0).0.speed(now + 1.0), 0.0);
    }

    #[test]
    fn a_flick_within_a_frame_has_speed() {
        let mut pace = Pace::new(3.0);
        pace.went(-30.0);
        assert!((pace.speed(3.0) + 1800.0).abs() < 1.0);
    }
}
