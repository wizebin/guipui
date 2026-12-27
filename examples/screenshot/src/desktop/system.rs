use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use arboard::{Clipboard, ImageData};
use guipui_window::Waker;
use guipui_window::dialog::Dialog;
#[cfg(target_os = "macos")]
use objc2::MainThreadMarker;
#[cfg(target_os = "macos")]
use objc2_app_kit::NSApplication;
#[cfg(target_os = "macos")]
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::files::read_png;

#[cfg(target_os = "macos")]
const PRIVACY: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

pub type Picked = Box<dyn FnOnce(Option<PathBuf>) + Send>;

pub trait System {
    fn copy_picture(&self, path: &Path) -> Result<(), String>;
    fn reveal(&self, path: &Path) -> Result<(), String>;
    fn ask_permission(&self);
    fn open_permission(&self) -> Result<(), String>;
    fn pick_folder(&self, from: &Path, picked: Picked);
    fn step_back(&self);
    fn step_forward(&self);
}

pub struct Computer {
    pub waker: Option<Waker>,
}

#[cfg(target_os = "macos")]
pub fn may_record() -> bool {
    CGPreflightScreenCaptureAccess()
}

#[cfg(windows)]
pub fn may_record() -> bool {
    true
}

fn run(command: &mut Command) -> Result<(), String> {
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(target_os = "macos")]
fn show_in_folder(path: &Path) -> Result<(), String> {
    run(Command::new("/usr/bin/open").arg("-R").arg(path))
}

#[cfg(windows)]
fn show_in_folder(path: &Path) -> Result<(), String> {
    // Explorer reads its own command line, where only the path may be quoted.
    run(Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn show_in_folder(path: &Path) -> Result<(), String> {
    run(Command::new("xdg-open").arg(path.parent().unwrap_or(path)))
}

impl System for Computer {
    fn copy_picture(&self, path: &Path) -> Result<(), String> {
        let picture = read_png(path).ok_or("The picture can't be read.")?;
        let (width, height) = (picture.width as usize, picture.height as usize);
        let image = ImageData { width, height, bytes: Cow::Owned(picture.data) };
        Clipboard::new().and_then(|mut clipboard| clipboard.set_image(image)).map_err(|error| error.to_string())
    }

    fn reveal(&self, path: &Path) -> Result<(), String> {
        if path.exists() { show_in_folder(path) } else { Err("That file has been moved or deleted.".to_owned()) }
    }

    #[cfg(target_os = "macos")]
    fn ask_permission(&self) {
        CGRequestScreenCaptureAccess();
    }

    #[cfg(not(target_os = "macos"))]
    fn ask_permission(&self) {}

    #[cfg(target_os = "macos")]
    fn open_permission(&self) -> Result<(), String> {
        run(Command::new("/usr/bin/open").arg(PRIVACY))
    }

    #[cfg(not(target_os = "macos"))]
    fn open_permission(&self) -> Result<(), String> {
        Ok(())
    }

    fn pick_folder(&self, from: &Path, picked: Picked) {
        if let Some(waker) = &self.waker {
            Dialog::new().title("Save captures in").starts_in(from).open_folder(waker, picked);
        }
    }

    #[cfg(target_os = "macos")]
    fn step_back(&self) {
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).hide(None);
        }
    }

    #[cfg(target_os = "macos")]
    fn step_forward(&self) {
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).unhideWithoutActivation();
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn step_back(&self) {}

    #[cfg(not(target_os = "macos"))]
    fn step_forward(&self) {}
}

pub struct Pretend;

impl System for Pretend {
    fn copy_picture(&self, _path: &Path) -> Result<(), String> {
        Ok(())
    }

    fn reveal(&self, _path: &Path) -> Result<(), String> {
        Ok(())
    }

    fn ask_permission(&self) {}

    fn open_permission(&self) -> Result<(), String> {
        Ok(())
    }

    fn pick_folder(&self, _from: &Path, picked: Picked) {
        picked(None);
    }

    fn step_back(&self) {}

    fn step_forward(&self) {}
}
