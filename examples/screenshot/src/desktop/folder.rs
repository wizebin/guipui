use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;

use directories::UserDirs;
#[cfg(windows)]
use windows_sys::Win32::System::Com::CoTaskMemFree;
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::{FOLDERID_Screenshots, SHGetKnownFolderPath};

pub fn system_folder() -> PathBuf {
    let user = UserDirs::new();
    let home = user.as_ref().map(|user| user.home_dir().to_owned()).unwrap_or_default();
    let desktop = user.as_ref().and_then(|user| user.desktop_dir().map(Path::to_owned)).unwrap_or(home.join("Desktop"));
    configured(&home).filter(|folder| folder.is_dir()).unwrap_or(desktop)
}

#[cfg(target_os = "macos")]
fn configured(home: &Path) -> Option<PathBuf> {
    let output =
        Command::new("/usr/bin/defaults").args(["read", "com.apple.screencapture", "location"]).output().ok()?;
    let said = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| expanded(&said, home)).flatten()
}

#[cfg(windows)]
fn configured(_home: &Path) -> Option<PathBuf> {
    let mut found = std::ptr::null_mut();
    // SAFETY: the folder's id is a constant and `found` is somewhere to write the answer.
    let result = unsafe { SHGetKnownFolderPath(&FOLDERID_Screenshots, 0, std::ptr::null_mut(), &mut found) };
    let path = (result >= 0 && !found.is_null()).then(|| {
        // SAFETY: the system gave a string that ends with a zero.
        let length = (0..).take_while(|at| unsafe { *found.add(*at) } != 0).count();
        // SAFETY: that many characters were just read.
        PathBuf::from(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(found, length) }))
    });
    // SAFETY: it's ours to free, and freeing null does nothing.
    unsafe { CoTaskMemFree(found.cast()) };
    path
}

#[cfg(not(any(target_os = "macos", windows)))]
fn configured(_home: &Path) -> Option<PathBuf> {
    UserDirs::new()?.picture_dir().map(|pictures| pictures.join("Screenshots"))
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn expanded(said: &str, home: &Path) -> Option<PathBuf> {
    let said = said.trim_end_matches(['\n', '\r']);
    let said = said.strip_prefix("file://").unwrap_or(said);
    match said.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => Some(home.join(rest.trim_start_matches('/'))),
        _ => Some(PathBuf::from(said)).filter(|path| path.is_absolute()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::expanded;

    #[test]
    #[cfg(unix)]
    fn what_the_system_says_becomes_a_path() {
        let home = Path::new("/home/someone");
        assert_eq!(expanded("~/Pictures/Shots\n", home), Some(PathBuf::from("/home/someone/Pictures/Shots")));
        assert_eq!(expanded("~\n", home), Some(PathBuf::from("/home/someone/")));
        assert_eq!(expanded("/Volumes/Big one/Shots\n", home), Some(PathBuf::from("/Volumes/Big one/Shots")));
        assert_eq!(expanded("file:///tmp/shots", home), Some(PathBuf::from("/tmp/shots")));
        assert_eq!(expanded("", home), None);
        assert_eq!(expanded("Pictures", home), None);
    }
}
