//! `cargo guipui` makes an application, gives one what a phone needs, and runs and builds it there.

mod android;
mod doctor;
mod ios;
mod named;
mod run;
mod template;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::named::Named;
use crate::template::Made;

const HELP: &str = "\
Makes guipui applications, and runs and builds them for phones.

cargo guipui new <folder> [--id com.example.app]    a new application for every system
cargo guipui add ios|android [--id com.example.app] gives the application here a phone's project
cargo guipui update                                 renews guipui's own files in ios and android
cargo guipui doctor [ios|android]                   says what's missing for a phone, and how to get it
cargo guipui run ios|android [--release]            runs it on a phone that's plugged in, or a simulated one
cargo guipui build ios|android [--release]          builds it, and says where it is

--device <name or id>   which phone, for run
--team <ten letters>    your Apple team, for a real iPhone";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phone {
    Ios,
    Android,
}

impl Phone {
    fn read(word: &str) -> Result<Phone, String> {
        match word {
            "ios" => Ok(Phone::Ios),
            "android" => Ok(Phone::Android),
            _ => Err(format!("there's ios and android, and no {word}")),
        }
    }

    fn files(self) -> &'static [Made] {
        match self {
            Phone::Ios => template::IOS,
            Phone::Android => template::ANDROID,
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Phone::Ios => "ios",
            Phone::Android => "android",
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    words: Vec<String>,
    release: bool,
    id: Option<String>,
    device: Option<String>,
    team: Option<String>,
}

impl Asked {
    fn read(given: impl IntoIterator<Item = String>) -> Result<Asked, String> {
        let mut asked = Asked::default();
        let mut given = given.into_iter();
        while let Some(word) = given.next() {
            let mut value = || given.next().ok_or(format!("{word} needs something after it"));
            match word.as_str() {
                "--help" | "-h" => return Ok(Asked { words: vec!["help".to_owned()], ..Asked::default() }),
                "--release" => asked.release = true,
                "--id" => asked.id = Some(value()?),
                "--device" => asked.device = Some(value()?),
                "--team" => asked.team = Some(value()?),
                _ if word.starts_with('-') => return Err(format!("there's no {word}")),
                _ => asked.words.push(word),
            }
        }
        Ok(asked)
    }
}

fn package_here() -> Result<(PathBuf, String), String> {
    let here = env::current_dir().map_err(|why| why.to_string())?;
    let manifest = std::fs::read_to_string(here.join("Cargo.toml"))
        .map_err(|_| "there's no Cargo.toml here. Go to the application's folder first".to_owned())?;
    let package = named::package_in(&manifest).ok_or("the Cargo.toml here is no package's")?;
    Ok((here, package))
}

fn new(folder: &str, asked: &Asked) -> Result<(), String> {
    let place = Path::new(folder);
    if place.exists() {
        return Err(format!("there's already a {folder}"));
    }
    let package = place.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let named = Named::new(&package, asked.id.as_deref())?;
    template::write(place, template::APP, &named)?;
    for phone in [Phone::Ios, Phone::Android] {
        add(place, phone, &named)?;
    }
    println!("Made {folder}. In it, `cargo run` opens a window, and `cargo guipui run ios` or `android` a phone.");
    Ok(())
}

fn add(place: &Path, phone: Phone, named: &Named) -> Result<(), String> {
    let folder = place.join(phone.folder());
    if folder.exists() {
        return Err(format!("there's already a {} here", phone.folder()));
    }
    template::write(&folder, phone.files(), named)
}

fn update(here: &Path) -> Result<(), String> {
    let phones = [Phone::Ios, Phone::Android].into_iter().filter(|phone| here.join(phone.folder()).exists());
    let mut any = false;
    for phone in phones {
        any = true;
        let changed = template::renew(&here.join(phone.folder()), phone.files())?;
        for file in &changed {
            println!("Renewed {}/{file}", phone.folder());
        }
        if changed.is_empty() {
            println!("{} is up to date", phone.folder());
        }
    }
    if !any {
        return Err("there's no ios or android here. `cargo guipui add` makes them".to_owned());
    }
    println!("These are for guipui {}. Use the same in Cargo.toml.", env!("CARGO_PKG_VERSION"));
    Ok(())
}

fn act(asked: &Asked) -> Result<(), String> {
    let words: Vec<&str> = asked.words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["help"] => {
            println!("{HELP}");
            Ok(())
        }
        ["new", folder] => new(folder, asked),
        ["add", phone] => {
            let phone = Phone::read(phone)?;
            let (here, package) = package_here()?;
            add(&here, phone, &Named::new(&package, asked.id.as_deref())?)?;
            println!("Made {}. The application starts there from `guipui_window::phone_main!(run);`", phone.folder());
            if !here.join("src/lib.rs").exists() {
                println!("It needs a src/lib.rs for that, with what main.rs does in a function of it.");
            }
            Ok(())
        }
        ["update"] => update(&package_here()?.0),
        ["doctor"] => doctor::look(&[Phone::Ios, Phone::Android]),
        ["doctor", phone] => doctor::look(&[Phone::read(phone)?]),
        [doing @ ("run" | "build"), phone] => {
            let phone = Phone::read(phone)?;
            let (here, _) = package_here()?;
            let folder = here.join(phone.folder());
            if !folder.exists() {
                return Err(format!("`cargo guipui add {}` comes first", phone.folder()));
            }
            match (phone, *doing == "run") {
                (Phone::Ios, true) => ios::run(&folder, asked),
                (Phone::Ios, false) => ios::build(&folder, asked),
                (Phone::Android, true) => android::run(&folder, asked),
                (Phone::Android, false) => android::build(&folder, asked),
            }
        }
        _ => Err(format!("there's no `cargo guipui {}`\n\n{HELP}", words.join(" "))),
    }
}

fn main() -> ExitCode {
    // Cargo gives the name it was asked for by as well.
    let given: Vec<String> = env::args().skip(1).collect();
    let own = usize::from(given.first().is_some_and(|word| word == "guipui"));
    match Asked::read(given.into_iter().skip(own)).and_then(|asked| act(&asked)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Asked;

    fn asked(words: &str) -> Result<Asked, String> {
        Asked::read(words.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn options_can_be_anywhere() {
        let read = asked("run --release ios --device Pixel").unwrap();
        assert_eq!((read.words, read.release), (vec!["run".to_owned(), "ios".to_owned()], true));
        assert_eq!(read.device.as_deref(), Some("Pixel"));
        assert_eq!(asked("run ios --help").unwrap().words, ["help"]);
        assert!(asked("run ios --team").is_err());
        assert!(asked("run ios --fast").is_err());
    }
}
