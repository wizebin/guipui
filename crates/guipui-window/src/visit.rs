#[cfg(windows)]
use std::ffi::OsString;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
use std::path::PathBuf;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
use std::process::{Command, Stdio};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
use std::thread;

#[cfg(target_os = "android")]
use crate::phone::android;
#[cfg(target_os = "ios")]
use crate::phone::ios;
#[cfg(target_os = "linux")]
use crate::system::portal;
#[cfg(target_arch = "wasm32")]
use crate::web;

/// Only for pages and mail, and with nothing in it that a program it's handed to could take for something else.
fn is_safe(address: &str) -> bool {
    let known = ["https://", "http://", "mailto:"].iter().any(|start| {
        address.get(..start.len()).is_some_and(|given| given.eq_ignore_ascii_case(start)) && address.len() > start.len()
    });
    known
        && !address
            .contains(|letter: char| letter.is_control() || letter.is_whitespace() || "\"'`<>\\^|".contains(letter))
}

pub(crate) fn visit(address: &str) {
    if !is_safe(address) {
        log::warn!("only web pages and mail can be visited, so this wasn't: {address:?}");
        return;
    }
    open(address);
}

#[cfg(target_arch = "wasm32")]
fn open(address: &str) {
    web::go(address);
}

#[cfg(target_os = "ios")]
fn open(address: &str) {
    ios::visit(address);
}

#[cfg(target_os = "android")]
fn open(address: &str) {
    android::visit(address);
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
fn open(address: &str) {
    let (program, first): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("/usr/bin/open", &[])
    } else if cfg!(windows) {
        ("rundll32.exe", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    let mut command = Command::new(program);
    command.args(first).arg(address);
    begin(command, address);
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
fn begin(mut command: Command, what: &str) {
    match command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => drop(thread::spawn(move || child.wait())),
        Err(problem) => log::warn!("{what} couldn't be opened: {problem}"),
    }
}

/// Nothing happens in a browser or on a phone, which keep files to themselves.
#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
pub(crate) fn show_file(_path: &Path) {}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub(crate) fn show_file(path: &Path) {
    match std::path::absolute(path) {
        Ok(path) if path.exists() => pick_out(path),
        _ => log::warn!("there's no {} to show", path.display()),
    }
}

#[cfg(target_os = "macos")]
fn pick_out(path: PathBuf) {
    let mut command = Command::new("/usr/bin/open");
    command.arg("-R").arg(&path);
    begin(command, &path.display().to_string());
}

#[cfg(windows)]
fn pick_out(path: PathBuf) {
    let mut asked = OsString::from("/select,\"");
    asked.push(&path);
    asked.push("\"");
    let mut command = Command::new("explorer.exe");
    // It reads its own quotes, only around the path.
    command.raw_arg(asked);
    begin(command, &path.display().to_string());
}

#[cfg(target_os = "linux")]
fn pick_out(path: PathBuf) {
    thread::spawn(move || {
        if portal::pick_out(&path).is_err() {
            let mut command = Command::new("xdg-open");
            command.arg(path.parent().unwrap_or(&path));
            begin(command, &path.display().to_string());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::is_safe;

    #[test]
    fn only_pages_and_mail_are_visited() {
        for good in ["https://example.com/a?b=c&d=e#f", "HTTP://example.com", "mailto:someone@example.com"] {
            assert!(is_safe(good), "{good}");
        }
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "/bin/sh",
            "-a",
            "https://",
            "https://a b",
            "https://a\"b",
            "",
        ] {
            assert!(!is_safe(bad), "{bad}");
        }
    }
}
