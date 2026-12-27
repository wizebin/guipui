use std::ffi::OsString;
use std::io;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "each system uses its own, and the tests check them all")]
pub enum Manager {
    Finder,
    Explorer,
    Files,
}

#[cfg(target_os = "macos")]
pub const MANAGER: Manager = Manager::Finder;
#[cfg(windows)]
pub const MANAGER: Manager = Manager::Explorer;
#[cfg(not(any(windows, target_os = "macos")))]
pub const MANAGER: Manager = Manager::Files;

impl Manager {
    pub fn invitation(self) -> &'static str {
        match self {
            Manager::Finder => "Show in Finder",
            Manager::Explorer => "Show in Explorer",
            Manager::Files => "Open its folder",
        }
    }

    pub fn arguments(self, path: &Path) -> (&'static str, Vec<OsString>) {
        match self {
            Manager::Finder => ("/usr/bin/open", vec!["-R".into(), path.into()]),
            Manager::Explorer => {
                // Explorer splits what follows at commas unless it's quoted, and a Windows path can't hold a quote.
                let mut quoted = OsString::from("\"");
                quoted.push(path);
                quoted.push("\"");
                ("explorer.exe", vec!["/select,".into(), quoted])
            }
            Manager::Files => ("xdg-open", vec![path.parent().unwrap_or(path).into()]),
        }
    }
}

#[cfg(windows)]
fn add(command: &mut Command, arguments: Vec<OsString>) {
    for argument in arguments {
        command.raw_arg(argument);
    }
}

#[cfg(not(windows))]
fn add(command: &mut Command, arguments: Vec<OsString>) {
    command.args(arguments);
}

pub fn command(path: &Path) -> Command {
    let (program, arguments) = MANAGER.arguments(path);
    let mut command = Command::new(program);
    add(&mut command, arguments);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

pub fn reveal(path: &Path) -> io::Result<()> {
    let mut child = command(path).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
