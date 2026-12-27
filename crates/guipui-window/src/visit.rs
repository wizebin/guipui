#[cfg(target_arch = "wasm32")]
use crate::web;
#[cfg(not(target_arch = "wasm32"))]
use std::process::{Command, Stdio};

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

#[cfg(not(target_arch = "wasm32"))]
fn open(address: &str) {
    let (program, first): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("/usr/bin/open", &[])
    } else if cfg!(windows) {
        ("rundll32.exe", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    let mut command = Command::new(program);
    command.args(first).arg(address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match command.spawn() {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(problem) => log::warn!("{address} couldn't be opened: {problem}"),
    }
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
