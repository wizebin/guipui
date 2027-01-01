//! The display shows frames evenly, but they're begun a little early or late. What moves by the time between them would
//! shake, so it's given even steps, and what they leave out is made up for a little at a time.

const LEARNS: f32 = 0.1;
/// As much as the first frame after a rest may have in it, or what moves would begin with a jump.
const BEGINS: f32 = 1.0 / 60.0;

/// Less than this is no rest: it's a slow screen, or the pointer moving now and then.
const RESTS: f32 = 0.05;

pub fn after_rest(seconds: f32, rested: bool) -> f32 {
    if rested && seconds > RESTS { seconds.min(BEGINS) } else { seconds }
}

#[derive(Default)]
pub struct Steps {
    usual: f32,
    owed: f32,
}

impl Steps {
    pub fn even(&mut self, seconds: f32) -> f32 {
        let real = seconds + std::mem::take(&mut self.owed);
        // One that's far off was missed, or came after a rest.
        let strays = (seconds - self.usual).abs() > self.usual * 0.4;
        self.usual += (seconds - self.usual) * if self.usual == 0.0 { 1.0 } else { LEARNS };
        if strays {
            return real.max(0.0);
        }
        let step = (self.usual + (real - self.usual) * LEARNS).max(0.0);
        self.owed = real - step;
        step
    }
}

#[cfg(test)]
mod tests {
    use super::Steps;

    #[test]
    fn frames_begun_early_or_late_are_steps_of_one_size_and_lose_no_time() {
        let mut steps = Steps::default();
        let begun: Vec<f32> = [8.3, 9.6, 7.0, 8.9, 7.7].repeat(60).iter().map(|part| part / 1000.0).collect();
        let told: Vec<f32> = begun.iter().map(|seconds| steps.even(*seconds)).collect();
        let settled = &told[50..];
        let most = settled.iter().copied().fold(0.0, f32::max);
        let least = settled.iter().copied().fold(1.0, f32::min);
        assert!(most - least < 0.000_6, "{least} to {most}");
        let (real, given): (f32, f32) = (begun.iter().sum(), told.iter().sum());
        assert!((real - given).abs() < 0.003, "{real} and {given}");
    }

    #[test]
    fn a_missed_frame_is_made_up_for_at_once() {
        let mut steps = Steps::default();
        for _ in 0..50 {
            steps.even(0.008);
        }
        assert!((steps.even(0.016) - 0.016).abs() < 0.000_1);
    }
}
