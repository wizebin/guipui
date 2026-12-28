use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::named::Named;

pub struct Made {
    /// `{{id}}` in it is the folders of the application's id.
    path: &'static str,
    held: &'static [u8],
    runs: bool,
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
    for Made { path, held, runs } in files {
        let place = folder.join(path.replace("{{id}}", &named.id.replace('.', "/")));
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
    use super::{ANDROID, APP, IOS, filled};
    use crate::named::Named;

    #[test]
    fn nothing_is_left_to_fill_in() {
        let named = Named::new("card-game", None).unwrap();
        for made in APP.iter().chain(IOS).chain(ANDROID) {
            let Ok(text) = std::str::from_utf8(made.held) else { continue };
            let text = filled(text, &named);
            assert!(!text.contains("{{"), "{} has something left to fill in", made.path);
        }
    }
}
