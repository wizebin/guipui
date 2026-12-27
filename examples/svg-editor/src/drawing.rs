use std::collections::HashMap;
use std::sync::Arc;

use kurbo::{Rect, Size};

use crate::document::Document;
use crate::render::{Typefaces, measure};
use crate::scene::{Outlines, Scene};
use crate::xml::Key;

pub struct Drawing {
    document: Document,
    revision: u64,
    typefaces: Typefaces,
    outlines: Outlines,
    measured: HashMap<Key, Rect>,
    measured_at: Option<u64>,
    scene: Option<Arc<Scene>>,
    pub hold_measures: bool,
}

impl Drawing {
    pub fn new(document: Document, typefaces: Typefaces) -> Drawing {
        Drawing {
            document,
            revision: 1,
            typefaces,
            outlines: Outlines::default(),
            measured: HashMap::new(),
            measured_at: None,
            scene: None,
            hold_measures: false,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Goes up with every change, and never means two different documents.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn skip_revisions(&mut self, past: u64) {
        self.revision += past;
        self.scene = None;
    }

    pub fn change<Changed>(&mut self, change: impl FnOnce(&mut Document) -> Changed) -> Changed {
        self.revision += 1;
        self.scene = None;
        change(&mut self.document)
    }

    pub fn replace(&mut self, document: Document) {
        self.change(|current| *current = document);
    }

    pub fn page(&self) -> Size {
        self.document.page().size()
    }

    pub fn scene(&mut self) -> Arc<Scene> {
        if let Some(scene) = &self.scene {
            return scene.clone();
        }
        if !self.hold_measures && self.measured_at != Some(self.revision) {
            self.measured = measure(&self.document, &self.typefaces);
            self.measured_at = Some(self.revision);
        }
        let scene = Arc::new(Scene::build(&self.document, &self.measured, &mut self.outlines));
        self.scene = Some(scene.clone());
        scene
    }

    pub fn settle(&mut self) {
        self.hold_measures = false;
        if self.measured_at != Some(self.revision) {
            self.scene = None;
        }
    }
}
