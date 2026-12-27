use std::sync::{Arc, Mutex};

type Told = Box<dyn Fn() + Send + Sync>;

struct Decision {
    answer: Mutex<Option<bool>>,
    told: Told,
}

impl Decision {
    fn decide(&self, answer: bool) {
        let mut known = self.answer.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if known.is_none() {
            *known = Some(answer);
            drop(known);
            (self.told)();
        }
    }
}

struct Asked(Arc<Decision>);

impl Drop for Asked {
    fn drop(&mut self) {
        self.0.decide(false);
    }
}

/// Something a client wants to do. It can travel in a message to a dialog that asks a person.
///
/// If every copy is dropped with no answer given, the answer is no.
#[derive(Clone)]
pub struct Proposal {
    pub client: String,
    pub what: String,
    pub risky: bool,
    asked: Arc<Asked>,
}

impl Proposal {
    pub(crate) fn new(client: String, what: String, risky: bool, told: Told) -> (Proposal, Answer) {
        let decision = Arc::new(Decision { answer: Mutex::new(None), told });
        let answer = Answer(decision.clone());
        (Proposal { client, what, risky, asked: Arc::new(Asked(decision)) }, answer)
    }

    pub fn is_waiting(&self) -> bool {
        self.asked.0.answer.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_none()
    }

    pub fn allow(&self) {
        self.asked.0.decide(true);
    }

    pub fn refuse(&self) {
        self.asked.0.decide(false);
    }
}

impl PartialEq for Proposal {
    fn eq(&self, other: &Proposal) -> bool {
        Arc::ptr_eq(&self.asked, &other.asked)
    }
}

impl std::fmt::Debug for Proposal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Proposal({:?})", self.what)
    }
}

pub(crate) struct Answer(Arc<Decision>);

impl Answer {
    pub fn get(&self) -> Option<bool> {
        *self.0.answer.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn expire(&self) {
        self.0.decide(false);
    }
}

pub enum Verdict<M> {
    Allow,
    Refuse(String),
    /// Raises this message, which should put the proposal to a person. Nothing else is done for any client until
    /// it's answered.
    Ask(M),
}
