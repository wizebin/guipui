//! `cargo guipui` makes an application, gives one what a phone needs, and runs and builds it there or as a web page.

mod android;
mod doctor;
mod ios;
mod mac;
mod named;
mod project;
mod run;
mod serve;
mod template;
mod web;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::named::Named;
use crate::template::Made;

/// How much of one file `update` shows.
const MOST_LINES: usize = 12;

const HELP: &str = "\
Makes guipui applications, and runs and builds them for phones, the web and a Mac.

cargo guipui new <folder> [--id com.example.app]    a new application for every system
cargo guipui add ios|android [--id com.example.app] gives the application here a phone's project
cargo guipui add mac [--id com.example.app]         gives it what a Mac's .app needs
cargo guipui update                                 renews guipui's own files in ios and android
cargo guipui doctor [ios|android|mac|web]           says what's missing to build for one, and how to get it
cargo guipui run ios|android [--release]            runs it on a phone that's plugged in, or a simulated one
cargo guipui run web [--release]                    runs it in a browser on this computer
cargo guipui run mac [--release]                    runs it from its .app
cargo guipui build ios|android|mac|web [--release]  builds it, and says where it is

--device <name or id>   which phone, for run
--team <ten letters>    your Apple team, for a real iPhone
--port <number>         where run web is, or else the first that's free from 8000
--universal             for Macs of both kinds, Apple's and Intel's
--sign <identity>       signs a Mac application with a Developer ID, for others to open
--notarize <profile>    and has Apple look it over, as `xcrun notarytool store-credentials` named the account";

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
            _ => Err(format!("there's ios, android, mac and web, and no {word}")),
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

/// Where an application can be built for, besides the computer it's built on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goes {
    To(Phone),
    Mac,
    Web,
}

impl Goes {
    fn read(word: &str) -> Result<Goes, String> {
        match word {
            "web" => Ok(Goes::Web),
            "mac" => Ok(Goes::Mac),
            _ => Phone::read(word).map(Goes::To),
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
    port: Option<String>,
    universal: bool,
    sign: Option<String>,
    notarize: Option<String>,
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
                "--universal" => asked.universal = true,
                "--sign" => asked.sign = Some(value()?),
                "--notarize" => asked.notarize = Some(value()?),
                "--id" => asked.id = Some(value()?),
                "--device" => asked.device = Some(value()?),
                "--team" => asked.team = Some(value()?),
                "--port" => asked.port = Some(value()?),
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
        add(place, phone.folder(), phone.files(), &named)?;
    }
    add(place, "mac", template::MAC, &named)?;
    println!(
        "Made {folder}. In it, `cargo run` opens a window, and `cargo guipui run ios`, `android` or `web` a phone or a page."
    );
    Ok(())
}

fn add(place: &Path, name: &str, files: &[Made], named: &Named) -> Result<(), String> {
    let folder = place.join(name);
    if folder.exists() {
        return Err(format!("there's already a {name} here"));
    }
    template::write(&folder, files, named)
}

fn update(here: &Path) -> Result<(), String> {
    let phones = [Phone::Ios, Phone::Android].into_iter().filter(|phone| here.join(phone.folder()).exists());
    let mut any = false;
    let mut any_lacking = false;
    for phone in phones {
        any = true;
        let changed = template::renew(&here.join(phone.folder()), phone.files())?;
        for file in &changed {
            println!("Renewed {}/{file}", phone.folder());
        }
        if changed.is_empty() {
            println!("guipui's own files in {} are up to date", phone.folder());
        }
        let lacking = template::lacking(&here.join(phone.folder()), phone.files());
        any_lacking |= !lacking.is_empty();
        for (file, lines) in lacking {
            println!("\n{}/{file} doesn't have these lines of a new project's:", phone.folder());
            for line in lines.iter().take(MOST_LINES) {
                println!("    {line}");
            }
            if lines.len() > MOST_LINES {
                println!("    and {} more", lines.len() - MOST_LINES);
            }
        }
    }
    if !any {
        return Err("there's no ios or android here. `cargo guipui add` makes them".to_owned());
    }
    if any_lacking {
        println!(
            "\nThey may be what you changed, or newer than your project. For those, `cargo guipui new` makes one to copy from.\n"
        );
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
        ["add", "web"] => {
            Err("a page needs nothing added: `cargo guipui run web` makes it. An index.html of your own goes in web"
                .to_owned())
        }
        ["add", "mac"] => {
            let (here, package) = package_here()?;
            add(&here, "mac", template::MAC, &Named::new(&package, asked.id.as_deref())?)?;
            println!(
                "Made mac, with what the application is called and its icon. `cargo guipui run mac` starts it from there."
            );
            Ok(())
        }
        ["add", phone] => {
            let phone = Phone::read(phone)?;
            let (here, package) = package_here()?;
            add(&here, phone.folder(), phone.files(), &Named::new(&package, asked.id.as_deref())?)?;
            println!("Made {}. The application starts there from `guipui_window::phone_main!(run);`", phone.folder());
            if !here.join("src/lib.rs").exists() {
                println!("It needs a src/lib.rs for that, with what main.rs does in a function of it.");
            }
            Ok(())
        }
        ["update"] => update(&package_here()?.0),
        ["doctor"] => doctor::look(&[Goes::To(Phone::Ios), Goes::To(Phone::Android), Goes::Mac, Goes::Web]),
        ["doctor", place] => doctor::look(&[Goes::read(place)?]),
        [doing @ ("run" | "build"), "web"] => {
            let (here, package) = package_here()?;
            if *doing == "run" { web::run(&here, &package, asked) } else { web::build(&here, &package, asked) }
        }
        [doing @ ("run" | "build"), "mac"] => {
            let (here, package) = package_here()?;
            if !here.join("mac").exists() {
                return Err("`cargo guipui add mac` comes first".to_owned());
            }
            if *doing == "run" { mac::run(&here, &package, asked) } else { mac::build(&here, &package, asked) }
        }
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
