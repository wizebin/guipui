use std::time::Duration;

use web_time::Instant;

use crate::document::Document;
use crate::drawing::Drawing;
use crate::operate::Outcome;
use crate::operate::outline::{Entry, outline};
use crate::render::Typefaces;
use crate::xml::Key;

const MOST_STEPS: usize = 300;
const SAME_CHANGE: Duration = Duration::from_millis(1200);

struct Step {
    label: String,
    document: Document,
    selection: Vec<Key>,
}

pub struct Editor {
    pub drawing: Drawing,
    selection: Vec<Key>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    adjusting: Option<(String, Instant)>,
    saved: String,
    saved_at: u64,
    differed_at: u64,
}

impl Editor {
    pub fn new(document: Document, typefaces: Typefaces) -> Editor {
        let saved = document.write();
        let drawing = Drawing::new(document, typefaces);
        let saved_at = drawing.revision();
        Editor {
            drawing,
            selection: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            adjusting: None,
            saved,
            saved_at,
            differed_at: 0,
        }
    }

    pub fn selection(&self) -> &[Key] {
        &self.selection
    }

    pub fn select(&mut self, keys: impl IntoIterator<Item = Key>) {
        let scene = self.drawing.scene();
        let mut places: Vec<usize> = keys.into_iter().filter_map(|key| scene.place(key)).collect();
        places.sort_unstable();
        places.dedup();
        let mut end = 0;
        self.selection.clear();
        for place in places {
            if place >= end {
                self.selection.push(scene.items[place].key);
                end = scene.items[place].end;
            }
        }
    }

    pub fn outline(&mut self) -> (Vec<Entry>, Vec<Key>) {
        (outline(&mut self.drawing), self.selection.clone())
    }

    pub fn perform<T>(&mut self, label: &str, act: impl FnOnce(&mut Drawing) -> Outcome<T>) -> Outcome<T> {
        let (before, revision) = (self.drawing.document().clone(), self.drawing.revision());
        match act(&mut self.drawing) {
            Ok(done) => {
                if self.drawing.revision() != revision {
                    self.record(label, before);
                }
                Ok(done)
            }
            Err(refusal) => {
                if self.drawing.revision() != revision {
                    self.drawing.replace(before);
                }
                Err(refusal)
            }
        }
    }

    pub fn adjust<T>(&mut self, label: &str, tag: &str, act: impl FnOnce(&mut Drawing) -> Outcome<T>) -> Outcome<T> {
        let tag = format!("{tag} {:?}", self.selection);
        let going_on = self.adjusting.as_ref().is_some_and(|(last, at)| *last == tag && at.elapsed() < SAME_CHANGE);
        let steps = self.undo.len();
        let done = self.perform(label, act);
        if done.is_ok() {
            if going_on && self.undo.len() > steps && steps > 0 {
                self.undo.pop();
            }
            self.adjusting = Some((tag, Instant::now()));
        }
        done
    }

    pub fn record(&mut self, label: &str, before: Document) {
        self.undo.push(Step { label: label.to_owned(), document: before, selection: self.selection.clone() });
        if self.undo.len() > MOST_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.adjusting = None;
        self.select(self.selection.clone());
    }

    fn swap(&mut self, step: Step) -> Step {
        let label = step.label;
        let undone = Step { label, document: self.drawing.document().clone(), selection: self.selection.clone() };
        self.drawing.replace(step.document);
        self.adjusting = None;
        self.select(step.selection);
        undone
    }

    pub fn undo(&mut self) -> Option<String> {
        let step = self.undo.pop()?;
        let label = step.label.clone();
        let undone = self.swap(step);
        self.redo.push(undone);
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let step = self.redo.pop()?;
        let label = step.label.clone();
        let done = self.swap(step);
        self.undo.push(done);
        Some(label)
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|step| step.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|step| step.label.as_str())
    }

    pub fn is_unsaved(&mut self) -> bool {
        let revision = self.drawing.revision();
        if revision == self.saved_at || revision == self.differed_at {
            return revision != self.saved_at;
        }
        let same = self.drawing.document().write() == self.saved;
        *(if same { &mut self.saved_at } else { &mut self.differed_at }) = revision;
        !same
    }

    pub fn start_after(&mut self, revision: u64) {
        self.drawing.skip_revisions(revision);
        self.saved_at = self.drawing.revision();
    }

    pub fn mark_saved(&mut self, text: String) {
        self.saved = text;
        self.saved_at = self.drawing.revision();
    }
}
