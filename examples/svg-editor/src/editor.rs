use std::time::Duration;

use guipui::history::{Change, History};

use crate::document::Document;
use crate::drawing::Drawing;
use crate::operate::Outcome;
use crate::operate::outline::{Entry, outline};
use crate::render::Typefaces;
use crate::xml::Key;

const SAME_CHANGE: Duration = Duration::from_millis(1200);

#[derive(PartialEq)]
struct Step {
    document: Document,
    selection: Vec<Key>,
}

pub struct Editor {
    pub drawing: Drawing,
    selection: Vec<Key>,
    history: History<Step>,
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
            history: History::default().rejoins(SAME_CHANGE),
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

    pub fn perform<T>(
        &mut self,
        change: impl Into<Change>,
        act: impl FnOnce(&mut Drawing) -> Outcome<T>,
    ) -> Outcome<T> {
        let (before, revision) = (self.drawing.document().clone(), self.drawing.revision());
        match act(&mut self.drawing) {
            Ok(done) => {
                if self.drawing.revision() != revision {
                    self.record(change, before);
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
        self.perform(Change::new(label).run(format!("{tag} {:?}", self.selection)), act)
    }

    pub fn end_run(&mut self) {
        self.history.end_run_at(&self.now());
    }

    pub fn record(&mut self, change: impl Into<Change>, before: Document) {
        self.history.record(change, Step { document: before, selection: self.selection.clone() });
        self.select(self.selection.clone());
    }

    fn now(&self) -> Step {
        Step { document: self.drawing.document().clone(), selection: self.selection.clone() }
    }

    fn restore(&mut self, step: Step) {
        self.drawing.replace(step.document);
        self.select(step.selection);
    }

    pub fn undo(&mut self) -> Option<String> {
        let label = self.history.undo_label()?.to_owned();
        let step = self.history.undo(self.now())?;
        self.restore(step);
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let label = self.history.redo_label()?.to_owned();
        let step = self.history.redo(self.now())?;
        self.restore(step);
        Some(label)
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.history.undo_label()
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.history.redo_label()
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
