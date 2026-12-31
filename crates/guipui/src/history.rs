//! Undo and redo, for a document that can be kept whole at each step, or for what each step changed.
//!
//! ```
//! use guipui::history::{Change, History};
//!
//! let mut history = History::default();
//! let mut document = "one".to_owned();
//!
//! history.record("Write", document.clone());
//! document.push_str(" two");
//! for size in 1..=3 {
//!     history.record(Change::new("Resize").run("size"), document.clone());
//!     document = format!("one two at {size}");
//! }
//! assert_eq!(history.undo_label(), Some("Resize"));
//! document = history.undo(document).unwrap();
//! assert_eq!(document, "one two");
//! document = history.redo(document).unwrap();
//! assert_eq!(document, "one two at 3");
//! ```

use std::collections::VecDeque;
use std::time::Duration;

use web_time::Instant;

const MOST_STEPS: usize = 300;

/// What a step is called, as in "Undo Resize". A `&str` or a `String` is one too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    label: String,
    run: Option<String>,
    weight: usize,
}

impl Change {
    pub fn new(label: impl Into<String>) -> Change {
        Change { label: label.into(), ..Change::default() }
    }

    /// Changes one after another with the same `run` are undone as one, as all those of one drag should be. `History::end_run`,
    /// `end_run_at` and anything else recorded, undone or redone come between them.
    pub fn run(mut self, run: impl Into<String>) -> Change {
        self.run = Some(run.into());
        self
    }

    /// What keeping it costs, in whatever `History::most_weight` is in.
    pub fn weight(mut self, weight: usize) -> Change {
        self.weight = weight;
        self
    }
}

impl From<&str> for Change {
    fn from(label: &str) -> Change {
        Change::new(label)
    }
}

impl From<String> for Change {
    fn from(label: String) -> Change {
        Change::new(label)
    }
}

#[derive(Clone, Debug)]
struct Step<State> {
    label: String,
    weight: usize,
    state: State,
}

#[derive(Clone, Debug)]
struct Run {
    name: String,
    last: Instant,
    ended: bool,
}

/// Steps back and forward. A `State` is all that a step should bring back, such as an `Arc` of the document along with what
/// was selected.
#[derive(Clone, Debug)]
pub struct History<State> {
    past: VecDeque<Step<State>>,
    future: Vec<Step<State>>,
    run: Option<Run>,
    rejoins: Duration,
    most_steps: usize,
    most_weight: usize,
}

impl<State> Default for History<State> {
    fn default() -> History<State> {
        History {
            past: VecDeque::new(),
            future: Vec::new(),
            run: None,
            rejoins: Duration::ZERO,
            most_steps: MOST_STEPS,
            most_weight: usize::MAX,
        }
    }
}

impl<State> History<State> {
    /// 300 unless it's told. The oldest go first.
    pub fn most_steps(mut self, steps: usize) -> Self {
        self.most_steps = steps;
        self
    }

    /// Lets the oldest go once all of them weigh more than this. The last is always kept.
    pub fn most_weight(mut self, weight: usize) -> Self {
        self.most_weight = weight;
        self
    }

    /// A run that has ended goes on if the next change is of the same one and comes within this long, as when an arrow is held.
    pub fn rejoins(mut self, within: Duration) -> Self {
        self.rejoins = within;
        self
    }

    /// Call it with the state from just before the change.
    pub fn record(&mut self, change: impl Into<Change>, before: State) {
        let Change { label, run, weight } = change.into();
        self.future.clear();
        let now = Instant::now();
        let last = std::mem::replace(&mut self.run, run.map(|name| Run { name, last: now, ended: false }));
        if let (Some(last), Some(run)) = (last, &self.run)
            && last.name == run.name
            && (!last.ended || now.duration_since(last.last) < self.rejoins)
            && let Some(step) = self.past.back_mut()
        {
            step.weight = step.weight.saturating_add(weight);
        } else {
            self.past.push_back(Step { label, weight, state: before });
        }
        self.let_go_of_the_oldest();
    }

    fn let_go_of_the_oldest(&mut self) {
        let mut weight = self.past.iter().fold(0usize, |sum, step| sum.saturating_add(step.weight));
        while self.past.len() > self.most_steps || (weight > self.most_weight && self.past.len() > 1) {
            let Some(oldest) = self.past.pop_front() else { return };
            weight = weight.saturating_sub(oldest.weight);
        }
    }

    /// What's recorded next is a step of its own, unless it `rejoins`. For `on_let_go`, or right after a change that nothing
    /// else ends.
    pub fn end_run(&mut self) {
        self.run.iter_mut().for_each(|run| run.ended = true);
    }

    /// As `end_run`, and forgets the run's step if everything is as it was before it, as when a drag is put back with Escape.
    pub fn end_run_at(&mut self, now: &State)
    where
        State: PartialEq,
    {
        let going = self.run.as_ref().is_some_and(|run| !run.ended);
        if going && self.past.back().is_some_and(|step| step.state == *now) {
            self.past.pop_back();
            self.run = None;
        } else {
            self.end_run();
        }
    }

    /// Gives the state to go back to, and keeps `now` to come forward to.
    pub fn undo(&mut self, now: State) -> Option<State> {
        self.run = None;
        let Step { label, weight, state } = self.past.pop_back()?;
        self.future.push(Step { label, weight, state: now });
        Some(state)
    }

    pub fn redo(&mut self, now: State) -> Option<State> {
        self.run = None;
        let Step { label, weight, state } = self.future.pop()?;
        self.past.push_back(Step { label, weight, state: now });
        Some(state)
    }

    /// As `undo`, for a `State` that's only what a step changed: `swap` puts it back, and gives what was there instead. False with
    /// nothing to undo.
    pub fn undo_with(&mut self, swap: impl FnOnce(State) -> State) -> bool {
        self.run = None;
        let Some(Step { label, weight, state }) = self.past.pop_back() else { return false };
        self.future.push(Step { label, weight, state: swap(state) });
        true
    }

    pub fn redo_with(&mut self, swap: impl FnOnce(State) -> State) -> bool {
        self.run = None;
        let Some(Step { label, weight, state }) = self.future.pop() else { return false };
        self.past.push_back(Step { label, weight, state: swap(state) });
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// What `undo` would take back.
    pub fn undo_label(&self) -> Option<&str> {
        self.past.back().map(|step| step.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.future.last().map(|step| step.label.as_str())
    }
}
