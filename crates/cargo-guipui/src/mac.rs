//! Puts a Mac application together: a folder with the program, its icon and what's `shipped`, signed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use crate::Asked;
use crate::doctor::installed;
use crate::project::{Project, SHIPPED, cargo, copy};
use crate::run::{heard, show};

/// What Rust builds for each kind of Mac.
pub const KINDS: &[&str] = &["aarch64-apple-darwin", "x86_64-apple-darwin"];
/// The name an `.icns` is in the application by.
const ICON: &str = "icon";
const SIDES: [u32; 5] = [16, 32, 128, 256, 512];

fn plist(doing: &[&str], place: &Path) -> Command {
    let mut command = Command::new("/usr/bin/plutil");
    command.args(doing).arg(place);
    command
}

fn word(plist_at: &Path, key: &str) -> Result<String, String> {
    let said = heard(&mut plist(&["-extract", key, "raw"], plist_at));
    said.map(|said| said.trim().to_owned()).map_err(|_| format!("{} has no {key}", plist_at.display()))
}

/// Puts a word in unless the application has its own.
fn give(plist_at: &Path, key: &str, value: &str) -> Result<(), String> {
    let has = plist(&["-extract", key, "raw"], plist_at).output().is_ok_and(|ended| ended.status.success());
    if has { Ok(()) } else { show(&mut plist(&["-insert", key, "-string", value], plist_at)) }
}

/// Builds the program, and gives where it is.
fn program(here: &Path, (package, name): (&str, &str), project: &Project, asked: &Asked) -> Result<PathBuf, String> {
    let (profile, folder) = if asked.release { ("release", "release") } else { ("dev", "debug") };
    let oldest = word(&here.join("mac/Info.plist"), "LSMinimumSystemVersion")?;
    let build = |kind: Option<&str>| {
        let mut command = cargo();
        command.args(["build", "--package", package, "--bin", name, "--profile", profile]).current_dir(here);
        command.args(kind.into_iter().flat_map(|kind| ["--target", kind]));
        show(command.env("MACOSX_DEPLOYMENT_TARGET", &oldest))?;
        Ok(project.target.join(kind.unwrap_or_default()).join(folder).join(name))
    };
    if !asked.universal {
        return build(None);
    }
    installed(KINDS)?;
    let built = KINDS.iter().map(|kind| build(Some(kind))).collect::<Result<Vec<PathBuf>, String>>()?;
    let both = project.target.join("mac").join(format!("{package}-universal"));
    both.parent().map_or(Ok(()), fs::create_dir_all).map_err(|why| why.to_string())?;
    show(Command::new("lipo").arg("-create").args(built).arg("-output").arg(&both))?;
    Ok(both)
}

/// Makes every size a Mac shows it at from the one picture.
fn icon(picture: &Path, to: &Path) -> Result<(), String> {
    let set = env::temp_dir().join(format!("guipui-{}.iconset", std::process::id()));
    fs::create_dir_all(&set).map_err(|why| why.to_string())?;
    let sizes = SIDES.iter().flat_map(|side| [(*side, "", *side), (*side, "@2x", side * 2)]);
    let made = sizes.into_iter().try_for_each(|(side, twice, pixels)| {
        let (pixels, place) = (pixels.to_string(), set.join(format!("icon_{side}x{side}{twice}.png")));
        heard(Command::new("sips").args(["-z", &pixels, &pixels]).arg(picture).arg("--out").arg(place)).map(drop)
    });
    let made = made.and_then(|()| show(Command::new("iconutil").args(["-c", "icns", "-o"]).arg(to).arg(&set)));
    fs::remove_dir_all(&set).ok();
    made
}

fn sign(here: &Path, application: &Path, asked: &Asked) -> Result<(), String> {
    let mut command = Command::new("codesign");
    command.args(["--force", "--sign"]);
    match &asked.sign {
        Some(who) => command.args([who, "--options", "runtime", "--timestamp"]),
        // By nobody, which is enough for the Mac it was made on.
        None => command.arg("-"),
    };
    let allowed = here.join("mac/entitlements.plist");
    if allowed.exists() {
        command.arg("--entitlements").arg(allowed);
    }
    show(command.arg(application))
}

/// Has Apple look it over, which takes some minutes, and puts its word that it did in the application.
fn notarize(application: &Path, account: &str) -> Result<(), String> {
    let sent = application.with_extension("zip");
    show(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(application).arg(&sent))?;
    let asked = ["notarytool", "submit", "--wait", "--keychain-profile", account];
    let told = show(Command::new("xcrun").args(asked).arg(&sent));
    fs::remove_file(&sent).ok();
    told?;
    // It says it went well for one that Apple turned down, but there's nothing to staple then.
    show(Command::new("xcrun").args(["stapler", "staple"]).arg(application))
}

fn application(here: &Path, package: &str, asked: &Asked) -> Result<(PathBuf, String), String> {
    if !cfg!(target_os = "macos") {
        return Err("only a Mac can make an application for one".to_owned());
    }
    if asked.notarize.is_some() && asked.sign.is_none() {
        return Err("--notarize needs --sign too, with a Developer ID".to_owned());
    }
    let own = here.join("mac");
    let about = own.join("Info.plist");
    let (name, title) = (word(&about, "CFBundleExecutable")?, word(&about, "CFBundleName")?);
    let project = Project::at(here, package)?;
    let program = program(here, (package, &name), &project, asked)?;

    let made = project.target.join("mac").join(package).join(format!("{title}.app"));
    let problem = |why| format!("{} couldn't be written: {why}", made.display());
    if made.exists() {
        fs::remove_dir_all(&made).map_err(problem)?;
    }
    let (inside, resources) = (made.join("Contents"), made.join("Contents/Resources"));
    fs::create_dir_all(inside.join("MacOS")).map_err(problem)?;
    fs::create_dir_all(&resources).map_err(problem)?;
    fs::copy(program, inside.join("MacOS").join(&name)).map_err(problem)?;
    let about_it = inside.join("Info.plist");
    fs::copy(&about, &about_it).map_err(problem)?;
    give(&about_it, "CFBundleShortVersionString", &project.version)?;
    give(&about_it, "CFBundleVersion", &project.version)?;
    let (picture, whole) = (own.join("icon.png"), own.join("icon.icns"));
    let icon_at = resources.join(format!("{ICON}.icns"));
    if whole.exists() {
        fs::copy(whole, icon_at).map_err(problem)?;
        give(&about_it, "CFBundleIconFile", ICON)?;
    } else if picture.exists() {
        icon(&picture, &icon_at)?;
        give(&about_it, "CFBundleIconFile", ICON)?;
    }
    let shipped = here.join(SHIPPED);
    if shipped.is_dir() {
        copy(&shipped, &resources.join(SHIPPED)).map_err(problem)?;
    }
    sign(here, &made, asked)?;
    if let Some(account) = &asked.notarize {
        notarize(&made, account)?;
    }
    Ok((made, name))
}

pub fn build(here: &Path, package: &str, asked: &Asked) -> Result<(), String> {
    println!("{}", application(here, package, asked)?.0.display());
    if asked.sign.is_none() {
        println!(
            "It's signed for this Mac. To give it to others, `--sign` it with a Developer ID and `--notarize` it."
        );
    }
    Ok(())
}

/// Starts the program where it is in the application, so that what it says is seen here.
pub fn run(here: &Path, package: &str, asked: &Asked) -> Result<(), String> {
    let (made, name) = application(here, package, asked)?;
    show(&mut Command::new(made.join("Contents/MacOS").join(name)))
}
