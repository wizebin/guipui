use std::fs;
use std::io::{Error, Result as Done};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DELAYS: [u32; 4] = [0, 3, 5, 10];
pub const RATES: [u32; 4] = [10, 15, 20, 30];
pub const LIMITS: [u32; 4] = [10, 30, 60, 120];
pub const RECENT: usize = 5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: Option<PathBuf>,
    pub delay: u32,
    pub rate: u32,
    pub limit: u32,
    pub full: bool,
    pub light: bool,
    pub shortcuts: String,
    pub recent: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            folder: None,
            delay: 0,
            rate: 15,
            limit: 30,
            full: false,
            light: false,
            shortcuts: String::new(),
            recent: Vec::new(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        let read = fs::read(path).ok().and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok());
        let mut settings = read.unwrap_or_default();
        let usual = Settings::default();
        let known = |value: u32, all: &[u32], usual: u32| if all.contains(&value) { value } else { usual };
        settings.delay = known(settings.delay, &DELAYS, usual.delay);
        settings.rate = known(settings.rate, &RATES, usual.rate);
        settings.limit = known(settings.limit, &LIMITS, usual.limit);
        settings.recent.truncate(RECENT);
        settings
    }

    pub fn save(&self, path: &Path) -> Done<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let part = path.with_extension("part");
        fs::write(&part, serde_json::to_vec_pretty(self).map_err(Error::other)?)?;
        fs::rename(part, path)
    }

    pub fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|known| *known != path);
        self.recent.insert(0, path);
        self.recent.truncate(RECENT);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use tempfile::tempdir;

    use super::Settings;

    #[test]
    fn they_come_back_as_they_were_and_survive_a_bad_file() {
        let folder = tempdir().expect("a folder is made");
        let path = folder.path().join("deeper").join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());
        let mut settings = Settings { delay: 5, folder: Some(PathBuf::from("pictures")), ..Settings::default() };
        settings.remember(PathBuf::from("one.png"));
        settings.save(&path).expect("it saves");
        assert_eq!(Settings::load(&path), settings);
        fs::write(&path, r#"{"delay": 7, "rate": 0, "light": true}"#).expect("it writes");
        assert_eq!(Settings::load(&path), Settings { light: true, ..Settings::default() });
        fs::write(&path, "{nonsense").expect("it writes");
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn the_newest_few_are_remembered_once_each() {
        let mut settings = Settings::default();
        for name in ["one", "two", "three", "four", "five", "six", "three"] {
            settings.remember(PathBuf::from(name));
        }
        let names: Vec<_> = settings.recent.iter().map(|path| path.display().to_string()).collect();
        assert_eq!(names, ["three", "six", "five", "four", "two"]);
    }
}
