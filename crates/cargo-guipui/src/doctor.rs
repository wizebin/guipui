//! Looks for everything a phone's build needs, so that what's missing is known before one fails for it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use crate::{Goes, Phone, android, mac};

/// As in the template's `build.gradle.kts`.
const NDK: &str = "28.2.13676358";
const XCODE: u32 = 16;
const JAVA: u32 = 17;

/// What was looked for: how it is, or how to get it.
struct Found {
    what: &'static str,
    is: Result<String, String>,
}

fn found(what: &'static str, is: Result<String, String>) -> Found {
    Found { what, is }
}

/// What it says, wherever it says it. Java's version is among its errors.
pub fn said(program: impl AsRef<Path>, given: &[&str]) -> Option<String> {
    let ended = Command::new(program.as_ref()).args(given).output().ok().filter(|ended| ended.status.success())?;
    let [out, err] = [ended.stdout, ended.stderr].map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    Some(if out.trim().is_empty() { err } else { out })
}

/// The first number in it, but for Java's old way of saying 8 as 1.8.
fn version(words: &str) -> Option<u32> {
    let from = words.find(|letter: char| letter.is_ascii_digit())?;
    let mut parts = words[from..].split(|letter: char| !letter.is_ascii_digit());
    match parts.next()?.parse().ok()? {
        1 => parts.next()?.parse().ok(),
        first => Some(first),
    }
}

fn at_least(words: Option<String>, least: u32, how: &str) -> Result<String, String> {
    let Some(words) = words else { return Err(how.to_owned()) };
    let line = words.lines().next().unwrap_or_default().trim().to_owned();
    if version(&line).is_some_and(|version| version >= least) {
        Ok(line)
    } else {
        Err(format!("this is {line}. {how}"))
    }
}

/// What Rust builds a page as.
pub const WEB: &[&str] = &["wasm32-unknown-unknown"];

/// Without rustup there's no telling, and the build says it.
pub fn installed(wanted: &[&str]) -> Result<(), String> {
    let has = said("rustup", &["target", "list", "--installed"]);
    let lacks = has.and_then(|has| lacking(&has, wanted));
    lacks.map_or(Ok(()), |lacks| Err(format!("`rustup target add {lacks}` comes first")))
}

fn targets(wanted: &[&str]) -> Result<String, String> {
    let how = format!("rustup target add {}", wanted.join(" "));
    let Some(installed) = said("rustup", &["target", "list", "--installed"]) else {
        return Err(format!("rustup wasn't found, from https://rustup.rs. Then: {how}"));
    };
    lacking(&installed, wanted).map_or_else(|| Ok(wanted.join(", ")), |lacks| Err(format!("rustup target add {lacks}")))
}

fn lacking(installed: &str, wanted: &[&str]) -> Option<String> {
    let lacks: Vec<&str> =
        wanted.iter().copied().filter(|wanted| !installed.lines().any(|line| line.trim() == *wanted)).collect();
    (!lacks.is_empty()).then(|| lacks.join(" "))
}

fn iphone() -> Vec<Found> {
    if !cfg!(target_os = "macos") {
        return vec![found("a Mac", Err("only a Mac can build for iPhones".to_owned()))];
    }
    let xcode = said("xcodebuild", &["-version"]);
    let how = "Install Xcode from the App Store, open it once, then: sudo xcode-select -s /Applications/Xcode.app";
    let simulators =
        said("xcrun", &["simctl", "list", "devices", "available"]).filter(|listed| listed.contains("iPhone"));
    vec![
        found("Rust for iPhones", targets(&["aarch64-apple-ios", "aarch64-apple-ios-sim"])),
        found("Xcode", at_least(xcode, XCODE, how)),
        found(
            "A simulator",
            simulators.map(|_| "there's an iPhone".to_owned()).ok_or("xcodebuild -downloadPlatform iOS".to_owned()),
        ),
    ]
}

/// Only running it needs one.
fn connected() -> String {
    let listed = android::adb().ok().and_then(|adb| said(adb, &["devices"]));
    match android::devices(&listed.unwrap_or_default()).as_slice() {
        [] => "No phone is connected yet. Open an emulator, or plug one in with USB debugging on".to_owned(),
        phones => format!("Connected: {}", phones.join(", ")),
    }
}

/// The one Gradle would use.
fn java() -> PathBuf {
    env::var_os("JAVA_HOME").map_or_else(|| PathBuf::from("java"), |home| PathBuf::from(home).join("bin/java"))
}

fn android() -> Vec<Found> {
    let tools = android::tools();
    let kit = tools.clone().and_then(|tools| {
        let kits = tools.join("ndk");
        let has: Vec<String> = fs::read_dir(&kits)
            .map(|all| all.flatten().map(|kit| kit.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        if has.iter().any(|kit| kit == NDK) {
            return Ok(NDK.to_owned());
        }
        let how = "In Android Studio: Settings, Android SDK, SDK Tools, Show Package Details, NDK";
        let others = if has.is_empty() { String::new() } else { format!("this has {}. ", has.join(", ")) };
        Err(format!("{others}{how} {NDK}"))
    });
    vec![
        found("Rust for Android", targets(&["aarch64-linux-android"])),
        found("Android's tools", tools.map(|tools| tools.display().to_string())),
        found("Its NDK", kit),
        found(
            "Java",
            at_least(
                said(java(), &["-version"]),
                JAVA,
                "Install Java 17 or later, and set JAVA_HOME if there are several",
            ),
        ),
    ]
}

fn desk() -> Vec<Found> {
    if !cfg!(target_os = "macos") {
        return vec![found("a Mac", Err("only a Mac can make an application for one".to_owned()))];
    }
    let tools = said("xcrun", &["-f", "iconutil"]).map(|place| place.trim().to_owned());
    vec![
        found("Apple's tools", tools.ok_or("xcode-select --install".to_owned())),
        found("Rust for both kinds of Mac, which only --universal needs", targets(mac::KINDS)),
    ]
}

/// Its other tool is gotten as it's needed.
fn page() -> Vec<Found> {
    vec![found("Rust for the web", targets(WEB))]
}

pub fn look(places: &[Goes]) -> Result<(), String> {
    let mut missing = 0;
    for place in places {
        let (name, all) = match place {
            Goes::To(Phone::Ios) => ("iPhone", iphone()),
            Goes::To(Phone::Android) => ("Android", android()),
            Goes::Mac => ("Mac", desk()),
            Goes::Web => ("Web", page()),
        };
        println!("{name}");
        for Found { what, is } in all {
            match is {
                Ok(how) => println!("  ok       {what}: {how}"),
                Err(how) => {
                    missing += 1;
                    println!("  missing  {what}: {how}");
                }
            }
        }
        if *place == Goes::To(Phone::Android) {
            println!("  {}", connected());
        }
    }
    match missing {
        0 => Ok(()),
        1 => Err("1 thing is missing".to_owned()),
        _ => Err(format!("{missing} things are missing")),
    }
}

#[cfg(test)]
mod tests {
    use super::{NDK, at_least, lacking, version};

    #[test]
    fn versions_are_read_from_what_each_says() {
        let said = ["Xcode 27.1", "openjdk version \"21.0.8\" 2025-07-15", "java version \"1.8.0_292\"", "none"];
        assert_eq!(said.map(version), [Some(27), Some(21), Some(8), None]);
        assert!(
            at_least(Some("Xcode 15.4\nBuild 1".to_owned()), 16, "Get it")
                .unwrap_err()
                .starts_with("this is Xcode 15.4. ")
        );
        assert_eq!(at_least(None, 16, "Get it"), Err("Get it".to_owned()));
    }

    #[test]
    fn only_the_targets_that_arent_there_are_asked_for() {
        assert_eq!(lacking("a\nb\n", &["b", "c"]).as_deref(), Some("c"));
        assert_eq!(lacking("a\nb\n", &["b"]), None);
    }

    #[test]
    fn its_the_ndk_the_template_asks_for() {
        assert!(include_str!("../templates/android/app/build.gradle.kts").contains(&format!("ndkVersion = \"{NDK}\"")));
    }
}
