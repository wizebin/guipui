use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use guipui::ui::Ui;
use guipui_window::app::Handle;

use crate::people::Person;
use crate::store::{Saver, load};

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Loaded(Result<Vec<Person>, String>),
    Saved(Result<(), String>),
    Search(String),
    Open,
    Name(String),
    Email(String),
    Add,
    Cancel,
}

#[derive(Debug, PartialEq)]
pub enum Status {
    Loading,
    Saving,
    Saved,
    Failed(String),
}

/// What's in the dialog. Nothing's said to be wrong until adding has been tried.
#[derive(Default)]
pub struct Draft {
    pub person: Person,
    pub tried: bool,
}

impl Draft {
    pub fn name_problem(&self) -> Option<&'static str> {
        self.person.name.trim().is_empty().then_some("Everyone needs a name")
    }

    pub fn email_problem(&self) -> Option<&'static str> {
        let email = self.person.email.trim();
        let good = email.split_once('@').is_some_and(|(before, after)| !before.is_empty() && after.contains('.'));
        (!good).then_some("That isn't an email address")
    }
}

pub struct App {
    pub people: Arc<Vec<Person>>,
    pub sought: String,
    pub draft: Option<Draft>,
    pub status: Status,
    pub saver: Saver,
}

impl App {
    pub fn new(path: PathBuf, handle: Handle<Msg>) -> App {
        let saved = handle.clone();
        let saver = Saver::new(path.clone(), move |done| {
            saved.send(Msg::Saved(done.map_err(told)));
        });
        handle.work(move || Msg::Loaded(load(&path).map_err(told)));
        App { people: Arc::default(), sought: String::new(), draft: None, status: Status::Loading, saver }
    }

    pub fn found(&self) -> Vec<usize> {
        (0..self.people.len()).filter(|index| self.people[*index].matches(&self.sought)).collect()
    }

    pub fn take(&mut self, message: Msg, ui: &mut Ui<Msg>) {
        match message {
            Msg::Loaded(Ok(people)) => {
                self.people = Arc::new(people);
                self.status = Status::Saved;
            }
            Msg::Loaded(Err(why)) | Msg::Saved(Err(why)) => self.status = Status::Failed(why),
            Msg::Saved(Ok(())) => self.status = Status::Saved,
            Msg::Search(words) => self.sought = words,
            Msg::Open => self.draft = Some(Draft::default()),
            Msg::Name(name) => self.change(|person| person.name = name),
            Msg::Email(email) => self.change(|person| person.email = email),
            Msg::Add => self.add(ui),
            Msg::Cancel => self.draft = None,
        }
    }

    fn change(&mut self, change: impl FnOnce(&mut Person)) {
        if let Some(draft) = &mut self.draft {
            change(&mut draft.person);
        }
    }

    fn add(&mut self, ui: &mut Ui<Msg>) {
        let Some(draft) = &mut self.draft else { return };
        draft.tried = true;
        if draft.name_problem().is_some() {
            ui.focus_key("name");
            return;
        }
        if draft.email_problem().is_some() {
            ui.focus_key("email");
            return;
        }
        let person = std::mem::take(&mut draft.person);
        self.draft = None;
        Arc::make_mut(&mut self.people).push(person);
        self.status = Status::Saving;
        self.saver.save(self.people.clone());
    }
}

fn told(error: io::Error) -> String {
    error.to_string()
}
