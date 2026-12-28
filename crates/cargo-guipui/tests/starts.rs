//! What `cargo guipui new` writes has to build with the guipui it was released with.

use std::fs;
use std::path::Path;

#[path = "../templates/app/src/lib.rs"]
mod made;

#[test]
fn a_new_application_builds() {
    let _: fn() -> Result<(), guipui_window::RunError> = made::run;
}

/// The example has its own copies, as every application does.
#[test]
fn the_example_calls_as_a_new_application_would() {
    let pairs = [
        ("ios/App/Guipui.swift", "ios/App/Guipui.swift"),
        ("ios/App/Guipui.h", "ios/App/Guipui.h"),
        ("ios/App/App.swift", "ios/App/App.swift"),
        ("android/app/src/main/java/Guipui.kt", "android/app/src/main/java/com/guipui/Guipui.kt"),
    ];
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (template, example) in pairs {
        let made = fs::read_to_string(own.join("templates").join(template)).unwrap();
        let has = fs::read_to_string(own.join("../../examples/native-calls").join(example)).unwrap();
        assert!(made == has, "{template} isn't what the example has");
    }
}
