//! What `cargo guipui new` writes has to build with the guipui it was released with.

#[path = "../templates/app/src/lib.rs"]
mod made;

#[test]
fn a_new_application_builds() {
    let _: fn() -> Result<(), guipui_window::RunError> = made::run;
}
