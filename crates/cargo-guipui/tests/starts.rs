//! What `cargo guipui new` writes has to build with the guipui it was released with.

use std::fs;
use std::path::Path;

#[path = "../templates/app/src/lib.rs"]
mod made;

#[test]
fn a_new_application_builds() {
    let _: fn() -> Result<(), guipui_window::RunError> = made::run;
}

#[test]
fn the_files_of_guipuis_own_say_which_theyre_from() {
    let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates");
    for file in ["ios/App/Guipui.swift", "android/app/src/main/java/Guipui.kt"] {
        let text = fs::read_to_string(templates.join(file)).unwrap();
        assert!(text.contains(concat!("\"", env!("CARGO_PKG_VERSION"), "\"\n")), "{file} is from another");
    }
}

/// The examples have their own copies, as every application does.
#[test]
fn the_examples_have_what_a_new_application_would() {
    let android = ("android/app/src/main/java/Guipui.kt", "android/app/src/main/java/com/guipui/Guipui.kt");
    let ios = ["ios/App/Guipui.swift", "ios/App/Guipui.h", "ios/App/App.swift"].map(|file| (file, file));
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    let same = |example: &str, (template, copy): (&str, &str)| {
        let made = fs::read_to_string(own.join("templates").join(template)).unwrap();
        let has = fs::read_to_string(own.join("../../examples").join(example).join(copy)).unwrap();
        assert!(made == has, "{example} has another {template}");
    };
    for example in ["native-calls", "native-views"] {
        ios.into_iter().chain([android]).for_each(|pair| same(example, pair));
    }
    same("kitchen-sink", android);
}
