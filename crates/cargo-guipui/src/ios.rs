use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Asked;
use crate::run::{heard, show};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Simulator {
    name: String,
    id: String,
    booted: bool,
}

/// Reads lines such as `    iPhone 17 Pro (8A1F0C2E-...) (Shutdown)`.
fn simulators(listed: &str) -> Vec<Simulator> {
    let read = |line: &str| {
        let (rest, state) = line.trim().strip_suffix(')')?.rsplit_once(" (")?;
        let (name, id) = rest.strip_suffix(')')?.rsplit_once(" (")?;
        (id.len() == 36).then(|| Simulator { name: name.to_owned(), id: id.to_owned(), booted: state == "Booted" })
    };
    listed.lines().filter_map(read).collect()
}

/// One that's open, or else the newest iPhone.
fn chosen(simulators: &[Simulator], wanted: Option<&str>) -> Option<Simulator> {
    let is_wanted = |one: &&Simulator| wanted.is_none_or(|wanted| one.name == wanted || one.id == wanted);
    let open = simulators.iter().filter(is_wanted).find(|one| one.booted);
    let phone = || simulators.iter().rfind(|one| one.name.starts_with("iPhone"));
    let named = || simulators.iter().rfind(|one| is_wanted(one));
    open.or_else(|| if wanted.is_some() { named() } else { phone() }).cloned()
}

fn configuration(asked: &Asked) -> &'static str {
    if asked.release { "Release" } else { "Debug" }
}

/// Builds for `destination`, and gives where the application is.
fn made(folder: &Path, asked: &Asked, destination: &str, kind: &str) -> Result<PathBuf, String> {
    let built = folder.join("build");
    let mut command = Command::new("xcodebuild");
    command.arg("-project").arg(folder.join("App.xcodeproj")).args(["-scheme", "App", "-quiet"]);
    command.args(["-configuration", configuration(asked), "-destination", destination]);
    command.arg("-derivedDataPath").arg(&built);
    if let Some(team) = &asked.team {
        command.arg(format!("DEVELOPMENT_TEAM={team}"));
    }
    if kind == "iphoneos" {
        command.arg("-allowProvisioningUpdates");
    }
    show(command.arg("build"))?;
    Ok(built.join("Build/Products").join(format!("{}-{kind}", configuration(asked))).join("App.app"))
}

pub fn build(folder: &Path, asked: &Asked) -> Result<(), String> {
    let real = asked.team.is_some();
    let (destination, kind) =
        if real { ("generic/platform=iOS", "iphoneos") } else { ("generic/platform=iOS Simulator", "iphonesimulator") };
    println!("{}", made(folder, asked, destination, kind)?.display());
    Ok(())
}

fn id_of(application: &Path) -> Result<String, String> {
    let mut command = Command::new("/usr/bin/plutil");
    command.args(["-extract", "CFBundleIdentifier", "raw"]).arg(application.join("Info.plist"));
    heard(&mut command).map(|said| said.trim().to_owned())
}

pub fn run(folder: &Path, asked: &Asked) -> Result<(), String> {
    let listed = heard(Command::new("xcrun").args(["simctl", "list", "devices", "available"]))?;
    if let Some(simulator) = chosen(&simulators(&listed), asked.device.as_deref()).filter(|_| asked.team.is_none()) {
        return simulate(folder, asked, &simulator);
    }
    if let (Some(wanted), None) = (&asked.device, &asked.team) {
        return Err(format!(
            "no simulator is called {wanted}. `xcrun simctl list devices available` says which there are. \
             A real iPhone needs --team too"
        ));
    }
    let Some(device) = asked.device.as_deref().filter(|_| asked.team.is_some()) else {
        return Err(
            "a real iPhone needs --device and --team. `xcrun devicectl list devices` says which there are".into()
        );
    };
    let application = made(folder, asked, "generic/platform=iOS", "iphoneos")?;
    let phone = |doing: &[&str]| {
        let mut command = Command::new("xcrun");
        command.arg("devicectl").args(doing).args(["--device", device]);
        command
    };
    show(phone(&["device", "install", "app"]).arg(&application))?;
    show(phone(&["device", "process", "launch", "--console", "--terminate-existing"]).arg(id_of(&application)?))
}

/// Xcode 27.1 has it in Device Hub. It runs whether it can be seen or not.
fn show_simulator() {
    let opens =
        |name: &&str| Command::new("open").args(["-a", name]).output().is_ok_and(|ended| ended.status.success());
    if !["Simulator", "DeviceHub"].iter().any(opens) {
        println!("It's running, but what shows it couldn't be opened");
    }
}

fn simulate(folder: &Path, asked: &Asked, simulator: &Simulator) -> Result<(), String> {
    let Simulator { name, id, booted } = simulator;
    let application = made(folder, asked, &format!("platform=iOS Simulator,id={id}"), "iphonesimulator")?;
    println!("Running on {name}");
    if !booted {
        show(Command::new("xcrun").args(["simctl", "boot", id]))?;
    }
    show_simulator();
    show(Command::new("xcrun").args(["simctl", "bootstatus", id]))?;
    show(Command::new("xcrun").args(["simctl", "install", id]).arg(&application))?;
    let launch = ["simctl", "launch", "--console-pty", "--terminate-running-process", id];
    show(Command::new("xcrun").args(launch).arg(id_of(&application)?))
}

#[cfg(test)]
mod tests {
    use super::{chosen, simulators};

    const LISTED: &str = "\
== Devices ==
-- iOS 26.1 --
    iPhone 16e (11111111-1111-1111-1111-111111111111) (Shutdown)
    iPad (A16) (22222222-2222-2222-2222-222222222222) (Booted)
-- iOS 27.0 --
    iPhone 18 (33333333-3333-3333-3333-333333333333) (Shutdown)
";

    #[test]
    fn one_thats_open_is_chosen_and_then_the_newest() {
        let mut listed = simulators(LISTED);
        assert_eq!(listed.len(), 3);
        assert_eq!(chosen(&listed, None).unwrap().name, "iPad (A16)");
        listed[1].booted = false;
        assert_eq!(chosen(&listed, None).unwrap().name, "iPhone 18");
        assert_eq!(chosen(&listed, Some("iPhone 16e")).unwrap().name, "iPhone 16e");
        assert_eq!(chosen(&listed, Some("iPhone 3")), None);
    }
}
