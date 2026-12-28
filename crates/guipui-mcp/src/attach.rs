//! Clients attaching to an application that's already running.

use std::io::{self, ErrorKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

#[cfg(unix)]
use crate::attach::unix as system;
#[cfg(windows)]
use crate::attach::windows as system;
use crate::wire::{Link, Shared, lock};

#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;

const LONGEST: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Running {
    pub name: String,
    pub process: u32,
}

pub(crate) fn plain(name: &str) -> String {
    let safe = |letter: char| if letter.is_ascii_alphanumeric() { letter.to_ascii_lowercase() } else { '-' };
    let name: String = name.chars().map(safe).take(LONGEST).collect();
    if name.is_empty() { "app".to_owned() } else { name }
}

fn file(name: &str, process: u32, ending: &str) -> String {
    format!("{name}-{process}.{ending}")
}

fn parsed(file: &str, ending: &str) -> Option<Running> {
    let (name, process) = file.strip_suffix(ending)?.strip_suffix('.')?.rsplit_once('-')?;
    Some(Running { name: name.to_owned(), process: process.parse().ok()? })
}

pub fn running() -> io::Result<Vec<Running>> {
    let mut found = system::running()?;
    found.sort();
    Ok(found)
}

pub fn attach(wanted: &str) -> io::Result<()> {
    let matches =
        |running: &Running| running.name == plain(wanted) || format!("{}-{}", running.name, running.process) == wanted;
    let mut found: Vec<Running> = running()?.into_iter().filter(matches).collect();
    match (found.pop(), found.is_empty()) {
        (Some(running), true) => system::join(&running),
        (None, _) => Err(io::Error::new(ErrorKind::NotFound, "no application of that name is letting clients attach")),
        _ => Err(io::Error::other("more than one is running; say which, as list gives them")),
    }
}

pub(crate) struct Door {
    shut: Arc<AtomicBool>,
    links: Arc<std::sync::Mutex<Vec<Arc<Link>>>>,
    place: system::Place,
}

impl Door {
    pub fn open(name: &str, shared: Arc<Shared>) -> io::Result<Door> {
        let (place, listener) = system::listen(name)?;
        let shut = Arc::new(AtomicBool::new(false));
        let links: Arc<std::sync::Mutex<Vec<Arc<Link>>>> = Arc::default();
        let (shutting, known) = (shut.clone(), links.clone());
        thread::spawn(move || {
            loop {
                let served = system::accept(&listener, &shared);
                if shutting.load(Ordering::Relaxed) || shared.is_closed() {
                    if let Ok(link) = served {
                        link.drop_client();
                    }
                    break;
                }
                match served {
                    Ok(link) => {
                        let mut known = lock(&known);
                        known.retain(|link| !link.is_gone());
                        known.push(link);
                    }
                    Err(_) => thread::sleep(std::time::Duration::from_millis(200)),
                }
            }
        });
        Ok(Door { shut, links, place })
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.shut.store(true, Ordering::Relaxed);
        for link in lock(&self.links).drain(..) {
            link.drop_client();
        }
        system::leave(&self.place);
    }
}

#[cfg(test)]
mod tests {
    use super::{Running, file, parsed, plain};

    #[test]
    fn a_place_says_which_application_and_process_it_is() {
        let name = plain("My App/../x");
        assert_eq!(name, "my-app----x");
        assert_eq!(parsed(&file(&name, 42, "sock"), "sock"), Some(Running { name, process: 42 }));
        assert_eq!(parsed("nothing.sock", "sock"), None);
    }
}
