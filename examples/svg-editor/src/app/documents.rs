use std::path::{Path, PathBuf};

use guipui::file::File;
use kurbo::Rect;

use super::files::{OpenFile, read, write};
use super::{App, Dialog};
use crate::document::Document;
use crate::editor::Editor;
use crate::operate::Spot;
use crate::operate::arrange::bounds;
use crate::operate::exchange::{Landing, export, import};

pub const NEW_PAGE: (f64, f64) = (800.0, 600.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    New,
    Open,
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Saving {
    Drawing,
    Part(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Errand {
    AskOpen,
    AskImport,
    AskSave { name: String, saving: Saving },
    Close,
    SaveShortcuts,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    Open(File),
    Import(Vec<File>),
    Save(PathBuf, Saving),
    /// It's already written, as by a browser's download.
    Saved {
        file: File,
        saving: Saving,
        text: String,
    },
    Unsaved(String),
    Nothing,
}

impl App {
    pub fn guard(&mut self, then: Then) {
        if self.editor.is_unsaved() {
            self.dialog = Some(Dialog::Unsaved(then));
        } else {
            self.go_on(then);
        }
    }

    pub fn go_on(&mut self, then: Then) {
        self.dialog = None;
        self.after_save = None;
        match then {
            Then::New => self.start(Document::blank(NEW_PAGE.0, NEW_PAGE.1), None),
            Then::Open => self.errands.push(Errand::AskOpen),
            Then::Close => self.errands.push(Errand::Close),
        }
    }

    pub fn start(&mut self, document: Document, file: Option<OpenFile>) {
        let fresh = Editor::new(document, self.typefaces.clone());
        // Revisions go on from the last drawing's, so its pictures are never taken for this one's.
        let past = self.editor.drawing.revision();
        self.editor = fresh;
        self.editor.start_after(past);
        self.file = file;
        self.forget_work();
        self.camera.show(self.editor.drawing.document().page(), self.canvas.size());
    }

    pub fn open_file(&mut self, file: File) {
        match read(&file).and_then(|bytes| Document::read(&bytes)) {
            Ok(document) => self.start(document, Some(OpenFile::new(file))),
            Err(problem) => self.complain(format!("{} couldn't be opened: {problem}", file.name())),
        }
    }

    pub fn ask_import(&mut self) {
        self.errands.push(Errand::AskImport);
    }

    pub fn import_file(&mut self, file: &File) {
        let name = file.name();
        let text = read(file).and_then(|bytes| String::from_utf8(bytes).map_err(|_| "it isn't UTF-8 text".to_owned()));
        let text = match text {
            Ok(text) => text,
            Err(problem) => return self.complain(format!("{name} couldn't be brought in: {problem}")),
        };
        let landing = Landing::Centred(self.showing().center());
        let stem =
            Path::new(name).file_stem().map_or_else(|| name.to_owned(), |stem| stem.to_string_lossy().into_owned());
        let spot = Spot { parent: self.scope, ..Spot::default() };
        let made = self.editor.perform("import", |drawing| import(drawing, &text, spot, &landing, Some(&stem)));
        match made {
            Ok(made) => {
                self.editor.select(made);
                self.say(format!("Brought in {name}"));
            }
            Err(refusal) => self.complain(format!("{name} couldn't be brought in. {refusal}")),
        }
    }

    pub fn save(&mut self) {
        if self.file.as_ref().is_some_and(OpenFile::changed_elsewhere) {
            self.dialog = Some(Dialog::ChangedElsewhere);
        } else {
            self.save_anyway();
        }
    }

    pub fn save_as(&mut self) {
        let name = self.file.as_ref().map_or_else(|| "drawing.svg".to_owned(), |open| open.file.name().to_owned());
        self.errands.push(Errand::AskSave { name, saving: Saving::Drawing });
    }

    pub fn save_selection(&mut self) {
        let chosen = self.editor.selection().to_vec();
        match export(&mut self.editor.drawing, &chosen) {
            Ok(text) => {
                let name = match chosen[..] {
                    [only] => self.scene.item(only).map_or("selection", |item| &item.name),
                    _ => "selection",
                };
                let plain =
                    |letter: char| if letter.is_alphanumeric() || " -_".contains(letter) { letter } else { '-' };
                let name = format!("{}.svg", name.chars().map(plain).collect::<String>());
                self.errands.push(Errand::AskSave { name, saving: Saving::Part(text) });
            }
            Err(refusal) => self.complain(refusal.to_string()),
        }
    }

    pub fn save_to(&mut self, path: PathBuf, saving: Saving) {
        self.dialog = None;
        let (file, text) = (File::at(path.as_path()), self.text_of(&saving));
        match write(&path, &text) {
            Ok(()) => self.saved(file, &saving, text),
            Err(problem) => self.not_saved(format!("{} couldn't be saved: {problem}", file.name())),
        }
    }

    pub fn text_of(&self, saving: &Saving) -> String {
        match saving {
            Saving::Drawing => self.editor.drawing.document().write(),
            Saving::Part(text) => text.clone(),
        }
    }

    fn not_saved(&mut self, problem: String) {
        self.after_save = None;
        self.complain(problem);
    }

    fn saved(&mut self, file: File, saving: &Saving, text: String) {
        self.say(format!("Saved {}", file.name()));
        if *saving == Saving::Drawing {
            self.editor.mark_saved(text);
            self.file = Some(OpenFile::new(file));
            if let Some(then) = self.after_save.take() {
                self.go_on(then);
            }
        }
    }

    pub fn save_anyway(&mut self) {
        match self.file.as_ref().and_then(|open| open.file.path()).map(Path::to_owned) {
            Some(path) => self.save_to(path, Saving::Drawing),
            None => self.save_as(),
        }
    }

    pub fn chosen(&mut self, chosen: Chosen) {
        match chosen {
            Chosen::Open(file) => self.open_file(file),
            Chosen::Import(files) => files.iter().for_each(|file| self.import_file(file)),
            Chosen::Save(path, saving) => self.save_to(path, saving),
            Chosen::Saved { file, saving, text } => self.saved(file, &saving, text),
            Chosen::Unsaved(problem) => self.not_saved(format!("It couldn't be saved: {problem}")),
            Chosen::Nothing => self.after_save = None,
        }
    }

    pub fn may_close(&mut self) -> bool {
        if self.editor.is_unsaved() {
            self.dialog = Some(Dialog::Unsaved(Then::Close));
            return false;
        }
        true
    }

    pub fn title(&self) -> String {
        let name = self.file.as_ref().map_or_else(|| "Untitled".to_owned(), |open| open.file.name().to_owned());
        let mark = if self.unsaved { " (edited)" } else { "" };
        format!("{name}{mark}")
    }

    pub fn chosen_bounds(&self) -> Option<Rect> {
        bounds(&self.scene, self.editor.selection()).ok()
    }
}
