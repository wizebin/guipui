//! Playing a model's animations, each easing into the next.

use crate::model::{Joint, Model};

const CHANGE_SECONDS: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Playing {
    clip: usize,
    time: f32,
    loops: bool,
}

impl Playing {
    fn pose(&self, model: &Model) -> Vec<Joint> {
        model.pose(self.clip, self.time)
    }

    fn advance(&mut self, seconds: f32, model: &Model) -> bool {
        self.time += seconds;
        let long = model.clips().get(self.clip).map_or(0.0, |clip| clip.seconds);
        if self.time < long {
            return true;
        }
        self.time = if self.loops && long > 0.0 { self.time % long } else { long };
        self.loops
    }
}

/// Plays a model's clips, easing from each into the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    now: Option<Playing>,
    before: Option<(Playing, f32)>,
    after: Option<usize>,
}

impl Player {
    /// Loops a clip.
    pub fn play(&mut self, clip: usize) {
        if self.now.is_none_or(|now| now.clip != clip || !now.loops) {
            self.change(Playing { clip, time: 0.0, loops: true });
        }
        self.after = None;
    }

    /// Plays it through, then goes back to whatever was looping.
    pub fn play_once(&mut self, clip: usize) {
        self.after = self.now.filter(|now| now.loops).map(|now| now.clip).or(self.after);
        self.change(Playing { clip, time: 0.0, loops: false });
    }

    pub fn clip(&self) -> Option<usize> {
        self.now.map(|now| now.clip)
    }

    fn change(&mut self, next: Playing) {
        self.before = self.now.map(|now| (now, 0.0));
        self.now = Some(next);
    }

    /// Moves on by so many seconds.
    pub fn advance(&mut self, seconds: f32, model: &Model) {
        if let Some((before, eased)) = &mut self.before {
            before.advance(seconds, model);
            *eased += seconds / CHANGE_SECONDS;
        }
        self.before = self.before.filter(|(_, eased)| *eased < 1.0);
        let goes_on = self.now.as_mut().is_none_or(|now| now.advance(seconds, model));
        if let Some(after) = self.after.take_if(|_| !goes_on) {
            self.play(after);
        }
    }

    pub fn pose(&self, model: &Model) -> Vec<Joint> {
        let now = self.now.map_or_else(|| model.rest().to_vec(), |now| now.pose(model));
        let Some((before, eased)) = self.before else { return now };
        let part = eased * eased * (3.0 - 2.0 * eased);
        before.pose(model).iter().zip(&now).map(|(one, two)| one.toward(two, part)).collect()
    }
}
