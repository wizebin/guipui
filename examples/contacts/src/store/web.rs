use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::people::Person;

const PEOPLE: [(&str, &str); 12] = [
    ("Amara Quill", "amara@example.com"),
    ("Bram Oakley", "bram.oakley@example.org"),
    ("Celeste Marrow", "celeste@example.net"),
    ("Dario Finch", "dario.finch@example.com"),
    ("Esme Larkspur", "esme@example.org"),
    ("Felix Thornbury", "felix.t@example.net"),
    ("Greta Holloway", "greta@example.com"),
    ("Hugo Pemberly", "hugo.pemberly@example.org"),
    ("Imani Rowe", "imani@example.net"),
    ("Jonas Wickett", "jonas.wickett@example.com"),
    ("Kiri Ashdown", "kiri@example.org"),
    ("Leopold Vane", "leopold@example.net"),
];

/// A page has no files, so it begins with made-up people and forgets who's added.
pub fn load(_path: &Path) -> io::Result<Vec<Person>> {
    Ok(PEOPLE.map(|(name, email)| Person { name: name.to_owned(), email: email.to_owned() }).to_vec())
}

pub struct Saver {
    told: Box<dyn Fn(io::Result<()>)>,
}

impl Saver {
    pub fn new(_path: PathBuf, told: impl Fn(io::Result<()>) + 'static) -> Saver {
        Saver { told: Box::new(told) }
    }

    pub fn save(&self, _people: Arc<Vec<Person>>) {
        (self.told)(Ok(()));
    }

    pub fn finish(&mut self) {}
}
