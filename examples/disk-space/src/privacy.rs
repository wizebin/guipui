use std::collections::HashSet;
use std::path::{Path, PathBuf};

const ASKED_ABOUT: [&str; 14] = [
    "Desktop",
    "Documents",
    "Downloads",
    "Library/Application Support/AddressBook",
    "Library/Application Support/CallHistoryDB",
    "Library/Application Support/MobileSync",
    "Library/Calendars",
    "Library/CloudStorage",
    "Library/Containers",
    "Library/Group Containers",
    "Library/Mobile Documents",
    "Library/Reminders",
    "Music/Music",
    "Pictures/Photos Library.photoslibrary",
];

/// Only an application with Full Disk Access may open it, and trying never asks the user anything.
const FULL_ACCESS_ONLY: &str = "Library/Application Support/com.apple.TCC/TCC.db";

#[derive(Clone, Debug, Default)]
pub struct Privacy {
    asked_about: HashSet<PathBuf>,
}

impl Privacy {
    pub fn open() -> Privacy {
        Privacy::default()
    }

    pub fn of_this_system() -> Privacy {
        match std::env::home_dir() {
            Some(home) if cfg!(target_os = "macos") && std::fs::File::open(home.join(FULL_ACCESS_ONLY)).is_err() => {
                Privacy::guarding(&home)
            }
            _ => Privacy::open(),
        }
    }

    pub fn guarding(home: &Path) -> Privacy {
        Privacy { asked_about: ASKED_ABOUT.iter().map(|inside| home.join(inside)).collect() }
    }

    pub fn for_scan_of(mut self, root: &Path) -> Privacy {
        self.asked_about.retain(|folder| !root.starts_with(folder));
        self
    }

    pub fn would_ask(&self, folder: &Path) -> bool {
        !self.asked_about.is_empty() && self.asked_about.contains(folder)
    }
}
