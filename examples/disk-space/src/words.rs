use std::io::ErrorKind;
use std::time::Duration;

use crate::scan::Stopped;

const STEP: f64 = if cfg!(windows) { 1024.0 } else { 1000.0 };
const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];

pub fn size(bytes: u64) -> String {
    if (bytes as f64) < STEP {
        return format!("{bytes} B");
    }
    let mut amount = bytes as f64 / STEP;
    let mut unit = 0;
    while amount >= STEP - 0.5 && unit + 1 < UNITS.len() {
        amount /= STEP;
        unit += 1;
    }
    let digits = if amount < 9.95 { 1 } else { 0 };
    format!("{amount:.digits$} {}", UNITS[unit])
}

pub fn count(number: u64) -> String {
    let digits = number.to_string();
    let mut words = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            words.push(',');
        }
        words.push(digit);
    }
    words
}

pub fn counted(number: u64, one: &str, many: &str) -> String {
    format!("{} {}", count(number), if number == 1 { one } else { many })
}

pub fn files(number: u64) -> String {
    counted(number, "file", "files")
}

pub fn took(time: Duration) -> String {
    match time.as_millis() {
        short @ ..1000 => format!("{} ms", short.max(1)),
        _ => format!("{:.1} s", time.as_secs_f32()),
    }
}

pub fn share(part: u64, whole: u64) -> String {
    let percent = part as f64 / whole.max(1) as f64 * 100.0;
    if part > 0 && percent < 0.1 { "<0.1%".to_owned() } else { format!("{percent:.1}%") }
}

const MINUTE: u32 = 60;
const HOUR: u32 = 60 * MINUTE;
const DAY: u32 = 24 * HOUR;

pub fn age(changed: u32, now: u32) -> String {
    let past = now.saturating_sub(changed);
    match past {
        _ if changed == 0 => "unknown".to_owned(),
        _ if past < MINUTE => "just now".to_owned(),
        _ if past < HOUR => format!("{} min", past / MINUTE),
        _ if past < 2 * DAY => format!("{} h", past / HOUR),
        _ if past < 60 * DAY => format!("{} days", past / DAY),
        _ if past < 730 * DAY => format!("{} months", past / (30 * DAY)),
        _ => format!("{} years", past / (365 * DAY)),
    }
}

pub fn ago(changed: u32, now: u32) -> String {
    let age = age(changed, now);
    if age == "unknown" || age == "just now" { age } else { format!("{age} ago") }
}

pub fn kind(kind: &str) -> String {
    if kind.is_empty() { "No extension".to_owned() } else { format!(".{kind}") }
}

pub fn stopped(why: Stopped) -> &'static str {
    match why {
        Stopped::Cancelled => "Stopped.",
        Stopped::Unreadable(ErrorKind::PermissionDenied) => "There's no permission to read that folder.",
        Stopped::Unreadable(ErrorKind::NotFound) => "That folder isn't there any more.",
        Stopped::Unreadable(ErrorKind::NotADirectory) => "That's a file. Choose a folder.",
        Stopped::Unreadable(_) => "That folder couldn't be read.",
        Stopped::TooManyNames => "There are too many files there to hold in memory.",
    }
}
