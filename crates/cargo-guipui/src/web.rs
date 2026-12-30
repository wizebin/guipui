//! Makes a page of an application, and gives it to a browser.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use crate::Asked;
use crate::doctor::{WEB, installed, said};
use crate::named::Named;
use crate::run::{heard, show};
use crate::serve::serve;

const INDEX: &str = include_str!("../templates/index.html");
const TOOL: &str = "wasm-bindgen";
/// Files that go along with an application, which `guipui_window::shipped` finds.
const SHIPPED: &str = "shipped";

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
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

fn version_in(lock: &str) -> Option<String> {
    let after = lock.split_once(&format!("name = \"{TOOL}\""))?.1;
    after.split_once("version = \"")?.1.split_once('"').map(|(version, _)| version.to_owned())
}

/// It has to be exactly the version the application was built with, so each version is kept apart.
fn tool(workspace: &Path, target: &Path) -> Result<PathBuf, String> {
    let lock = fs::read_to_string(workspace.join("Cargo.lock")).map_err(|why| format!("no Cargo.lock: {why}"))?;
    let version = version_in(&lock).ok_or("there's no wasm-bindgen in Cargo.lock, which guipui-window brings")?;
    if said(TOOL, &["--version"]).is_some_and(|has| has.trim() == format!("{TOOL} {version}")) {
        return Ok(TOOL.into());
    }
    let root = target.join("tools").join(format!("{TOOL}-{version}"));
    let place = root.join("bin").join(format!("{TOOL}{}", env::consts::EXE_SUFFIX));
    if !place.exists() {
        println!("Getting {TOOL} {version}, which is needed once for each version of it");
        let wanted = ["install", "--quiet", "--locked", "--version", &version, "wasm-bindgen-cli", "--root"];
        show(cargo().args(wanted).arg(&root))?;
    }
    Ok(place)
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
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

/// Changes with what's in the files, so that a browser never runs an old one it kept.
fn made(page: &Path) -> std::io::Result<String> {
    let mut hasher = DefaultHasher::new();
    for file in ["app.js", "app_bg.wasm"] {
        fs::read(page.join(file))?.hash(&mut hasher);
    }
    Ok(format!("{:016x}", hasher.finish()))
}

fn page(here: &Path, package: &str, asked: &Asked) -> Result<PathBuf, String> {
    installed(WEB)?;
    let about = heard(cargo().args(["metadata", "--format-version", "1", "--no-deps"]).current_dir(here))?;
    let folder = |name: &str| word_in(&about, name).map(PathBuf::from).ok_or("cargo didn't say where it builds");
    let (workspace, target) = (folder("workspace_root")?, folder("target_directory")?);
    let has_own = |manifest: PathBuf| fs::read_to_string(manifest).is_ok_and(|held| held.contains("[profile.web]"));
    let profile = match (asked.release, has_own(workspace.join("Cargo.toml"))) {
        (false, _) => "dev",
        (true, true) => "web",
        (true, false) => "release",
    };
    let wanted = ["build", "--target", WEB[0], "--package", package, "--bin", package, "--profile", profile];
    show(cargo().args(wanted).current_dir(here))?;
    let tool = tool(&workspace, &target)?;
    let built = target.join(WEB[0]).join(if profile == "dev" { "debug" } else { profile });

    let page = target.join("web").join(package);
    let problem = |why| format!("{} couldn't be written: {why}", page.display());
    if page.exists() {
        fs::remove_dir_all(&page).map_err(problem)?;
    }
    fs::create_dir_all(&page).map_err(problem)?;
    let own = here.join("web");
    if own.is_dir() {
        copy(&own, &page).map_err(problem)?;
    }
    let shipped = here.join(SHIPPED);
    if shipped.is_dir() {
        copy(&shipped, &page.join(SHIPPED)).map_err(problem)?;
    }
    let mut making = Command::new(tool);
    making.args(["--target", "web", "--no-typescript", "--out-name", "app", "--out-dir"]).arg(&page);
    if asked.release {
        making.arg("--remove-name-section");
    }
    show(making.arg(built.join(format!("{package}.wasm"))))?;
    let index = page.join("index.html");
    let held = if index.exists() { fs::read_to_string(&index).map_err(problem)? } else { INDEX.to_owned() };
    let title = Named::new(package, None)?.title;
    // A browser asks for one that isn't there each time, unless it's given an empty one.
    let icon = if page.join("favicon.ico").exists() { "favicon.ico" } else { "data:," };
    let held =
        held.replace("{{icon}}", icon).replace("{{name}}", &title).replace("{{made}}", &made(&page).map_err(problem)?);
    fs::write(index, held).map_err(problem)?;
    Ok(page)
}

pub fn build(here: &Path, package: &str, asked: &Asked) -> Result<(), String> {
    let page = page(here, package, asked)?;
    println!("{}", page.display());
    println!("Any server of files can have it. `cargo guipui run web` shows it here.");
    Ok(())
}

pub fn run(here: &Path, package: &str, asked: &Asked) -> Result<(), String> {
    let port = asked.port.as_deref().map(str::parse).transpose().map_err(|_| "--port takes a number up to 65535")?;
    serve(page(here, package, asked)?, port, &Named::new(package, None)?.title)
}

#[cfg(test)]
mod tests {
    use super::{INDEX, version_in, word_in};

    #[test]
    fn what_cargo_says_is_read() {
        let about = r#"{"packages":[],"target_directory":"C:\\work\\target","workspace_root":"/a b"}"#;
        assert_eq!(word_in(about, "target_directory").as_deref(), Some("C:\\work\\target"));
        assert_eq!(word_in(about, "workspace_root").as_deref(), Some("/a b"));
        assert_eq!(word_in(about, "other"), None);
    }

    #[test]
    fn the_version_is_the_tools_own() {
        let lock = "[[package]]\nname = \"wasm-bindgen-futures\"\nversion = \"0.4.80\"\n\n[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.131\"\n";
        assert_eq!(version_in(lock).as_deref(), Some("0.2.131"));
        assert_eq!(version_in("[[package]]\nname = \"other\"\nversion = \"1.0.0\"\n"), None);
    }

    #[test]
    fn a_page_starts_what_was_built() {
        assert!(INDEX.contains("./app.js?{{made}}") && INDEX.contains("./app_bg.wasm?{{made}}"));
    }
}
