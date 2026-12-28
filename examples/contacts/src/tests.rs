use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;

use guipui::access::Role;
use guipui::event::Key;
use guipui::geometry::Size;
use guipui::paint::image::Textures;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_window::app::Handle;
use guipui_window::bench::Bench;

use crate::app::{App, Status};
use crate::people::Person;
use crate::store::{Saver, load, save};
use crate::view::view;

struct Driver(Bench<App>);

impl Driver {
    fn new(path: &Path) -> Driver {
        let path = path.to_owned();
        Driver(Bench::new(Size::new(480.0, 640.0), |handle, _| App::new(path, handle)))
    }

    /// For what its threads are doing.
    fn wait(&mut self) {
        self.0.wait_until(|app| !matches!(app.status, Status::Loading | Status::Saving));
    }

    fn press(&mut self, name: &str) {
        self.0.act(|ui| ui.activate_role(Role::Button, name));
    }

    fn write(&mut self, words: &str) {
        self.0.act(|ui| ui.type_text(words));
    }

    fn shows(&mut self, words: &str) -> bool {
        self.0.ui.visible_texts().iter().any(|text| text == words)
    }
}

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("contacts-{name}-{}.txt", process::id()));
    std::fs::remove_file(&path).ok();
    path
}

fn person(name: &str) -> Person {
    Person { name: name.to_owned(), email: format!("{}@example.com", name.to_lowercase()) }
}

#[test]
fn someone_is_added_once_everything_is_right_and_is_there_the_next_time() {
    let path = scratch("adding");
    let still_loading = App::new(path.clone(), Handle::apart().0);
    let mut waiting = Ui::new(Size::new(480.0, 640.0), view(&still_loading));
    assert!(waiting.visible_texts().iter().any(|text| text == "Loading…"));
    let mut driver = Driver::new(&path);
    driver.wait();
    driver.press("Add…");
    driver.write("Ada");
    assert!(!driver.shows("That isn't an email address"), "nothing's wrong until adding is tried");
    driver.0.act(|ui| ui.press(Key::Enter));
    assert!(driver.shows("That isn't an email address"));
    assert_eq!(driver.0.ui.focused_key().as_deref(), Some("email"));
    driver.write("ada@example.com");
    assert!(!driver.shows("That isn't an email address"), "it goes once it's put right");
    driver.press("Add");
    driver.wait();
    assert!(driver.shows("1 person") && driver.shows("ada@example.com"));

    let mut later = Driver::new(&path);
    later.wait();
    assert_eq!(*later.0.app().people, [person("Ada")]);
    std::fs::remove_file(path).ok();
}

#[test]
fn the_newest_of_many_quick_saves_is_the_one_kept() {
    let path = scratch("saving");
    let mut saver = Saver::new(path.clone(), |done| done.unwrap());
    let mut people = Vec::new();
    for count in 0..200 {
        people.push(person(&format!("Person{count}")));
        saver.save(Arc::new(people.clone()));
    }
    saver.finish();
    assert_eq!(load(&path).unwrap(), people);
    std::fs::remove_file(path).ok();
}

#[test]
fn searching_keeps_those_that_match() {
    let path = scratch("searching");
    save(&path, &["Ada", "Grace", "Alan"].map(person)).unwrap();
    let mut driver = Driver::new(&path);
    driver.wait();
    driver.0.ui.focus_key("search");
    driver.write("GRA");
    assert!(driver.shows("Grace") && !driver.shows("Ada"));
    driver.write("zzz");
    assert!(driver.shows("Nobody by that name"));
    std::fs::remove_file(path).ok();
}

#[test]
fn a_file_that_cannot_be_read_is_never_written_over() {
    let mut driver = Driver::new(&std::env::temp_dir());
    driver.wait();
    assert!(matches!(driver.0.app().status, Status::Failed(_)));
    assert!(driver.0.ui.by_role(Role::Button, "Add…").disabled);
    assert!(load(&scratch("missing")).unwrap().is_empty(), "one that isn't there yet is no trouble");
}

#[test]
fn it_draws() {
    let Ok(picture) = std::env::var("CONTACTS_SHOT") else { return };
    let path = scratch("drawing");
    save(&path, &["Ada", "Grace", "Alan", "Edsger", "Barbara"].map(person)).unwrap();
    let mut driver = Driver::new(&path);
    driver.wait();
    driver.press("Add…");
    driver.write("Katherine");
    driver.press("Add");
    let fonts = Fonts::new();
    fonts.load_system_fonts();
    let mut ui = Ui::new(Size::new(480.0, 640.0), view(&driver.0.app())).with_measure(fonts.clone());
    ui.run(0.5);
    ui.render(2.0, &fonts, &Textures::new()).save_png(picture).expect("the picture saves");
    std::fs::remove_file(path).ok();
}
