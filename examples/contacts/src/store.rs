use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};

use crate::people::Person;

/// A line for each, with a tab between the name and the address.
pub fn load(path: &Path) -> io::Result<Vec<Person>> {
    let lines = match fs::read_to_string(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        read => read?,
    };
    let person = |line: &str| {
        let (name, email) = line.split_once('\t')?;
        Some(Person { name: name.to_owned(), email: email.to_owned() })
    };
    Ok(lines.lines().filter_map(person).collect())
}

/// Saves on one thread, so an older list is never written over a newer one.
pub struct Saver {
    waiting: Option<Sender<Arc<Vec<Person>>>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    pub fn new(path: PathBuf, told: impl Fn(io::Result<()>) + Send + 'static) -> Saver {
        let (waiting, lists) = channel::<Arc<Vec<Person>>>();
        let thread = thread::spawn(move || {
            while let Ok(people) = lists.recv() {
                let newest = lists.try_iter().last().unwrap_or(people);
                told(save(&path, &newest));
            }
        });
        Saver { waiting: Some(waiting), thread: Some(thread) }
    }

    pub fn save(&self, people: Arc<Vec<Person>>) {
        if let Some(waiting) = &self.waiting {
            waiting.send(people).ok();
        }
    }

    /// Waits for the last to be written.
    pub fn finish(&mut self) {
        self.waiting = None;
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

pub fn save(path: &Path, people: &[Person]) -> io::Result<()> {
    let lines: String = people.iter().map(|person| format!("{}\t{}\n", person.name, person.email)).collect();
    let unfinished = path.with_extension("unfinished");
    fs::write(&unfinished, lines)?;
    fs::rename(unfinished, path)
}
