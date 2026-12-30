//! What cargo knows of an application, and what goes along with it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use crate::run::heard;

/// Files that go along with an application, which `guipui_window::shipped` finds.
pub const SHIPPED: &str = "shipped";

pub fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

pub struct Project {
    pub workspace: PathBuf,
    pub target: PathBuf,
    pub version: String,
}

impl Project {
    pub fn at(here: &Path, package: &str) -> Result<Project, String> {
        let about = heard(cargo().args(["metadata", "--format-version", "1", "--no-deps"]).current_dir(here))?;
        let word = |name: &str| word_in(&about, name).ok_or("cargo didn't say where it builds");
        Ok(Project {
            workspace: word("workspace_root")?.into(),
            target: word("target_directory")?.into(),
            version: version_of(&about, package).ok_or("cargo didn't say which version it is")?,
        })
    }
}

/// One of the words in what `cargo metadata` says, which is JSON.
fn word_in(json: &str, name: &str) -> Option<String> {
    let mut letters = json.split_once(&format!("\"{name}\":\""))?.1.chars();
    let mut word = String::new();
    loop {
        match letters.next()? {
            '"' => return Some(word),
            '\\' => word.push(letters.next()?),
            letter => word.push(letter),
        }
    }
}

fn version_of(json: &str, package: &str) -> Option<String> {
    let (_, after) = json.split_once(&format!("\"name\":\"{package}\",\"version\":\""))?;
    after.split_once('"').map(|(version, _)| version.to_owned())
}

pub fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let place = to.join(entry.file_name());
        // Follows links, as those of a `shipped` that's kept elsewhere are.
        if entry.path().is_dir() {
            copy(&entry.path(), &place)?;
        } else {
            fs::copy(entry.path(), place)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{version_of, word_in};

    #[test]
    fn what_cargo_says_is_read() {
        let about = r#"{"packages":[{"name":"cards-two","version":"2.0.0"},{"name":"cards","version":"1.2.0"}],"target_directory":"C:\\work\\target","workspace_root":"/a b"}"#;
        assert_eq!(word_in(about, "target_directory").as_deref(), Some("C:\\work\\target"));
        assert_eq!(word_in(about, "workspace_root").as_deref(), Some("/a b"));
        assert_eq!(word_in(about, "other"), None);
        assert_eq!(version_of(about, "cards").as_deref(), Some("1.2.0"));
    }
}
