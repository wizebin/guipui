use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;

use crate::format::Format;
use crate::highlight::{Highlight, Tint};

const FOLDER: &str = "Byte explorer";

/// Where the application keeps its own small files.
pub fn config_folder() -> Option<PathBuf> {
    let from = |name: &str| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    if let Some(folder) = from("BYTE_EXPLORER_CONFIG") {
        return Some(folder);
    }
    let folder = if cfg!(target_os = "macos") {
        from("HOME").map(|home| home.join("Library/Application Support"))
    } else if cfg!(windows) {
        from("APPDATA")
    } else {
        from("XDG_CONFIG_HOME").or_else(|| from("HOME").map(|home| home.join(".config")))
    };
    folder.map(|folder| folder.join(FOLDER))
}

pub fn journals(config: &Path) -> PathBuf {
    config.join("journals")
}

/// FNV-1a, which gives the same from one version to the next, unlike the hasher in `std`.
pub fn hashed(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |hash: u64, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3))
}

/// The name of our own file about another file.
pub fn named_for(path: &Path, extension: &str) -> String {
    format!("{:016x}.{extension}", hashed(path.as_os_str().as_encoded_bytes()))
}

fn highlights_for(config: &Path, path: &Path) -> PathBuf {
    config.join("highlights").join(named_for(path, "txt"))
}

pub fn load(config: &Path, path: &Path) -> Vec<Highlight> {
    let text = fs::read_to_string(highlights_for(config, path)).unwrap_or_default();
    read(&text, &path.to_string_lossy()).unwrap_or_default()
}

pub fn keep(config: &Path, path: &Path, highlights: &[Highlight]) -> io::Result<()> {
    let place = highlights_for(config, path);
    if highlights.is_empty() {
        return match fs::remove_file(&place) {
            Err(problem) if problem.kind() != io::ErrorKind::NotFound => Err(problem),
            _ => Ok(()),
        };
    }
    fs::create_dir_all(config.join("highlights"))?;
    let made = place.with_extension(format!("{}.new", process::id()));
    fs::write(&made, write(&path.to_string_lossy(), highlights))?;
    fs::rename(&made, &place)
}

const FIRST_LINE: &str = "byte explorer highlights 1";

fn write(name: &str, highlights: &[Highlight]) -> String {
    let mut text = format!("{FIRST_LINE}\n{}\n", one_line(name));
    for it in highlights {
        let (tint, format) = (it.tint.title(), it.format.code());
        text.push_str(&format!("{} {} {tint} {format} {}\n", it.start, it.end, one_line(&it.name)));
    }
    text
}

fn one_line(words: &str) -> String {
    words.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn many_lines(words: &str) -> String {
    let mut text = String::with_capacity(words.len());
    let mut letters = words.chars();
    while let Some(letter) = letters.next() {
        text.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some(other) => other,
                None => '\\',
            },
            letter => letter,
        });
    }
    text
}

/// None if it isn't about the file with this name. Lines that make no sense are left out.
fn read(text: &str, name: &str) -> Option<Vec<Highlight>> {
    let mut lines = text.lines();
    let ours = lines.next() == Some(FIRST_LINE) && lines.next().map(many_lines).as_deref() == Some(name);
    ours.then(|| lines.enumerate().filter_map(|(place, line)| read_line(place as u64 + 1, line)).collect())
}

fn read_line(id: u64, line: &str) -> Option<Highlight> {
    let mut parts = line.splitn(5, ' ');
    let start = parts.next()?.parse().ok()?;
    let end = parts.next()?.parse().ok()?;
    let tint = parts.next()?;
    let tint = Tint::ALL.into_iter().find(|own| own.title() == tint)?;
    let format = Format::coded(parts.next()?)?;
    let name = many_lines(parts.next().unwrap_or_default());
    (start < end).then_some(Highlight { id, start, end, tint, format, name })
}

#[cfg(test)]
mod tests;
