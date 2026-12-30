use std::collections::HashSet;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::named::Named;

pub struct Made {
    /// `{{id}}` in it is the folders of the application's id.
    path: &'static str,
    held: &'static [u8],
    runs: bool,
}

impl Made {
    /// Ours, and not for the application to change.
    fn is_ours(&self) -> bool {
        self.path.rsplit('/').next().is_some_and(|name| name.starts_with("Guipui."))
    }

    /// What a phone's build goes by, which an application adds to but seldom takes from.
    fn is_build(&self) -> bool {
        let endings = [".sh", ".kts", ".properties", ".xcconfig", ".pbxproj"];
        endings.iter().any(|ending| self.path.ends_with(ending))
    }

    fn place(&self, folder: &Path, named: &Named) -> PathBuf {
        folder.join(self.path.replace("{{id}}", &named.id.replace('.', "/")))
    }
}

macro_rules! files {
    ($folder:literal: $($path:literal $(from $from:literal)? $(($runs:ident))?),* $(,)?) => {
        &[$(files!(one $folder, $path $(, from $from)? $(, $runs)?)),*]
    };
    (one $folder:literal, $path:literal) => {
        Made { path: $path, held: include_bytes!(concat!("../templates/", $folder, "/", $path)), runs: false }
    };
    (one $folder:literal, $path:literal, runs) => {
        Made { path: $path, held: include_bytes!(concat!("../templates/", $folder, "/", $path)), runs: true }
    };
    (one $folder:literal, $path:literal, from $from:literal) => {
        Made { path: $path, held: include_bytes!(concat!("../templates/", $folder, "/", $from)), runs: false }
    };
}

pub const APP: &[Made] = files!("app":
    "Cargo.toml" from "cargo.toml.in",
    ".gitignore" from "gitignore",
    "src/main.rs",
    "src/lib.rs",
);

pub const IOS: &[Made] = files!("ios":
    ".gitignore" from "gitignore",
    "App/App.swift",
    "App/Calls.swift",
    "App/Guipui.swift",
    "App/Guipui.h",
    "App/App.xcconfig",
    "App/Info.plist",
    "App/Assets.xcassets/Contents.json",
    "App/Assets.xcassets/AppIcon.appiconset/Contents.json",
    "App.xcodeproj/project.pbxproj",
    "build-rust.sh" (runs),
);

pub const ANDROID: &[Made] = files!("android":
    ".gitignore" from "gitignore",
    "settings.gradle.kts",
    "build.gradle.kts",
    "gradle.properties",
    "gradlew" (runs),
    "gradlew.bat",
    "gradle/wrapper/gradle-wrapper.jar",
    "gradle/wrapper/gradle-wrapper.properties",
    "app/build.gradle.kts",
    "app/src/main/AndroidManifest.xml",
    "app/src/main/java/{{id}}/MainActivity.kt" from "app/src/main/java/MainActivity.kt",
    "app/src/main/java/{{id}}/Calls.kt" from "app/src/main/java/Calls.kt",
    "app/src/main/java/com/guipui/Guipui.kt" from "app/src/main/java/Guipui.kt",
    "app/src/main/res/drawable/icon.xml",
    "app/src/main/res/values/styles.xml",
);

pub const MAC: &[Made] = files!("mac": "Info.plist", "icon.png");

fn source() -> String {
    format!("git = \"{}\", tag = \"v{}\"", env!("CARGO_PKG_REPOSITORY"), env!("CARGO_PKG_VERSION"))
}

fn filled(text: &str, named: &Named) -> String {
    let filling = [
        ("{{package}}", &named.package),
        ("{{library}}", &named.library),
        ("{{name}}", &named.title),
        ("{{id}}", &named.id),
        ("{{source}}", &source()),
    ];
    filling.iter().fold(text.to_owned(), |text, (place, word)| text.replace(place, word))
}

pub fn write(folder: &Path, files: &[Made], named: &Named) -> Result<(), String> {
    for made @ Made { held, runs, .. } in files {
        let place = made.place(folder, named);
        let problem = |why| format!("{} couldn't be written: {why}", place.display());
        place.parent().map_or(Ok(()), fs::create_dir_all).map_err(problem)?;
        match std::str::from_utf8(held) {
            Ok(text) => fs::write(&place, filled(text, named)),
            Err(_) => fs::write(&place, held),
        }
        .map_err(problem)?;
        if *runs {
            let_run(&place).map_err(problem)?;
        }
    }
    Ok(())
}

/// Puts this version's own files over those of an earlier one, and gives the names of what that changed.
pub fn renew(folder: &Path, files: &[Made]) -> Result<Vec<String>, String> {
    let mut changed = Vec::new();
    for Made { path, held, .. } in files.iter().filter(|made| made.is_ours()) {
        let place = folder.join(path);
        if fs::read(&place).is_ok_and(|had| had == *held) {
            continue;
        }
        let problem = |why| format!("{} couldn't be written: {why}", place.display());
        place.parent().map_or(Ok(()), fs::create_dir_all).map_err(problem)?;
        fs::write(&place, held).map_err(problem)?;
        changed.push((*path).to_owned());
    }
    Ok(changed)
}

/// What a new project's build has that this one's doesn't, by the file it's in. Some of it is what the application changed.
pub fn lacking(folder: &Path, files: &[Made]) -> Vec<(&'static str, Vec<&'static str>)> {
    let lacks = |made: &Made| {
        let had = fs::read_to_string(folder.join(made.path)).ok()?;
        let had: HashSet<&str> = had.lines().map(str::trim).collect();
        let new = |line: &&str| {
            let says = line.trim();
            let told = says.is_empty() || says.starts_with('#') || says.starts_with("//") || says.contains("{{");
            !told && !had.contains(says)
        };
        let lines: Vec<&str> = std::str::from_utf8(made.held).ok()?.lines().filter(new).collect();
        (!lines.is_empty()).then_some((made.path, lines))
    };
    files.iter().filter(|made| made.is_build()).filter_map(lacks).collect()
}

#[cfg(unix)]
fn let_run(place: &Path) -> std::io::Result<()> {
    fs::set_permissions(place, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn let_run(_place: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::{ANDROID, APP, IOS, MAC, filled, lacking, renew, write};
    use crate::named::Named;

    #[test]
    fn nothing_is_left_to_fill_in() {
        let named = Named::new("card-game", None).unwrap();
        for made in APP.iter().chain(IOS).chain(ANDROID).chain(MAC) {
            let Ok(text) = std::str::from_utf8(made.held) else { continue };
            let text = filled(text, &named);
            assert!(!text.contains("{{"), "{} has something left to fill in", made.path);
        }
    }

    #[test]
    fn only_our_own_files_are_renewed() {
        let folder = env::temp_dir().join(format!("guipui-renewed-{}", process::id()));
        let named = Named::new("card-game", None).unwrap();
        for (files, ours, theirs) in [
            (IOS, "App/Guipui.swift", "App/Calls.swift"),
            (ANDROID, "app/src/main/java/com/guipui/Guipui.kt", "app/build.gradle.kts"),
        ] {
            write(&folder, files, &named).unwrap();
            assert_eq!(renew(&folder, files).unwrap(), [""; 0]);
            for file in [ours, theirs] {
                fs::write(folder.join(file), "changed").unwrap();
            }
            assert_eq!(renew(&folder, files).unwrap(), [ours]);
            assert_ne!(fs::read_to_string(folder.join(ours)).unwrap(), "changed");
            assert_eq!(fs::read_to_string(folder.join(theirs)).unwrap(), "changed");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_build_that_lacks_something_new_is_named() {
        let folder = env::temp_dir().join(format!("guipui-lacking-{}", process::id()));
        let named = Named::new("card-game", None).unwrap();
        for (files, name) in [(IOS, "build-rust.sh"), (ANDROID, "app/build.gradle.kts")] {
            write(&folder, files, &named).unwrap();
            assert_eq!(lacking(&folder, files), []);
            let place = folder.join(name);
            let whole = fs::read_to_string(&place).unwrap();
            fs::write(&place, format!("{whole}\nsomething of their own\n")).unwrap();
            assert_eq!(lacking(&folder, files), [], "adding to it is what it's for");
            let shipped = whole.lines().find(|line| line.contains("shipped") && !line.starts_with(['#', '/'])).unwrap();
            fs::write(&place, whole.replace(shipped, "")).unwrap();
            let found = lacking(&folder, files);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].0, name);
            assert!(found[0].1.contains(&shipped));
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
