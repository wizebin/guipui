use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Asked;
use crate::run::{heard, show};

pub fn tools() -> Result<PathBuf, String> {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    let told = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].into_iter().filter_map(env::var_os).map(PathBuf::from);
    let usual = ["Library/Android/sdk", "Android/Sdk", "AppData/Local/Android/Sdk"].map(|place| home.join(place));
    let found = told.chain(usual).find(|place| place.join("platform-tools").exists());
    found.ok_or_else(|| "Android's tools weren't found. Install Android Studio, or set ANDROID_HOME".to_owned())
}

pub fn adb() -> Result<PathBuf, String> {
    Ok(tools()?.join("platform-tools/adb"))
}

fn kind(asked: &Asked) -> &'static str {
    if asked.release { "release" } else { "debug" }
}

/// Builds it, and gives the folder it's in.
fn made(folder: &Path, asked: &Asked, for_trying: bool) -> Result<PathBuf, String> {
    let script = folder.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    let task = if asked.release { ":app:assembleRelease" } else { ":app:assembleDebug" };
    let mut gradle = Command::new(script);
    gradle.current_dir(folder).env("ANDROID_HOME", tools()?).args([task, "--quiet"]);
    if for_trying {
        gradle.arg("-PforTrying");
    }
    show(&mut gradle)?;
    Ok(folder.join("app/build/outputs/apk").join(kind(asked)))
}

const UNSIGNED: &str = "It isn't signed, and no phone takes one that isn't. android/keystore.properties says what with";

fn is_unsigned(package: &Path) -> bool {
    package.to_string_lossy().ends_with("-unsigned.apk")
}

fn package_in(folder: &Path, kind: &str) -> Result<PathBuf, String> {
    let names = [format!("app-{kind}.apk"), format!("app-{kind}-unsigned.apk")];
    let found = names.iter().map(|name| folder.join(name)).find(|place| place.exists());
    found.ok_or_else(|| format!("nothing was made in {}", folder.display()))
}

pub fn build(folder: &Path, asked: &Asked) -> Result<(), String> {
    let package = package_in(&made(folder, asked, false)?, kind(asked))?;
    println!("{}", package.display());
    if is_unsigned(&package) {
        println!("{UNSIGNED}");
    }
    Ok(())
}

/// Reads lines of an id, a tab and `device`.
pub fn devices(listed: &str) -> Vec<&str> {
    listed
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(_, is)| *is == "device")
        .map(|(id, _)| id)
        .collect()
}

/// What Gradle was told something is, such as the application's id.
fn told<'settings>(settings: &'settings str, name: &str) -> Option<&'settings str> {
    settings.lines().map(str::trim).find(|line| line.starts_with(name))?.split('"').nth(1)
}

pub fn run(folder: &Path, asked: &Asked) -> Result<(), String> {
    let program = adb()?;
    let listed = heard(Command::new(&program).arg("devices"))?;
    let found = devices(&listed);
    let device = match (&asked.device, found.as_slice()) {
        (Some(wanted), _) => wanted.as_str(),
        (None, [only]) => only,
        (None, []) => return Err("there's no phone plugged in, and no emulator open".to_owned()),
        (None, several) => return Err(format!("which one? --device is one of {}", several.join(", "))),
    };
    let settings = std::fs::read_to_string(folder.join("app/build.gradle.kts")).map_err(|why| why.to_string())?;
    let id = told(&settings, "applicationId").ok_or("app/build.gradle.kts has no applicationId")?;
    // The Kotlin stays where it was when an id is changed.
    let kotlin = told(&settings, "namespace").unwrap_or(id);
    let package = package_in(&made(folder, asked, true)?, kind(asked))?;
    if is_unsigned(&package) {
        return Err(UNSIGNED.to_owned());
    }
    let phone = |doing: &[&str]| {
        let mut command = Command::new(&program);
        command.args(["-s", device]).args(doing);
        command
    };
    show(phone(&["install", "-r"]).arg(package))?;
    heard(&mut phone(&["shell", "am", "force-stop", id]))?;
    heard(&mut phone(&["logcat", "-c"]))?;
    let started = heard(&mut phone(&["shell", "am", "start", "-W", "-n", &format!("{id}/{kotlin}.MainActivity")]))?;
    if let Some(why) = started.lines().find(|line| line.starts_with("Error:")) {
        return Err(format!("it couldn't be started. {why}"));
    }
    let process = phone(&["shell", "pidof", id]).output().map_err(|why| why.to_string())?;
    let process = String::from_utf8_lossy(&process.stdout).into_owned();
    if process.trim().is_empty() {
        show(&mut phone(&["logcat", "-d", "AndroidRuntime:E", "RustStdoutStderr:V", "DEBUG:F", "*:S"]))?;
        return Err("it closed as it started. What it said is above".to_owned());
    }
    show(&mut phone(&["logcat", "--pid", process.trim()]))
}

#[cfg(test)]
mod tests {
    use super::{devices, told};

    #[test]
    fn only_phones_that_answer_are_counted() {
        let listed = "List of devices attached\nemulator-5554\tdevice\nR5CT\tunauthorized\n\n";
        assert_eq!(devices(listed), ["emulator-5554"]);
    }

    #[test]
    fn the_id_is_read_from_gradles_settings() {
        let settings = "    namespace = \"a.b\"\n    applicationId = \"com.example.app\"\n";
        assert_eq!(
            (told(settings, "applicationId"), told(settings, "namespace")),
            (Some("com.example.app"), Some("a.b"))
        );
    }
}
