use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use guipui::access::Role;
use guipui::event::{Key, Response};
use guipui::geometry::Size;
use guipui::paint::image::Textures;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_window::app::Handle;

use crate::app::{App, Msg, Status};
use crate::people::Person;
use crate::store::{Saver, load, save};
use crate::view::view;

/// The application with no window. What its threads send is waited for instead.
struct Driver {
    app: App,
    ui: Ui<Msg>,
    sent: Receiver<Msg>,
}

impl Driver {
    fn new(path: &Path) -> Driver {
        let (handle, sent) = Handle::apart();
        let app = App::new(path.to_owned(), handle);
        let ui = Ui::new(Size::new(480.0, 640.0), view(&app));
        Driver { app, ui, sent }
    }

    fn take(&mut self, message: Msg) {
        self.app.take(message, &mut self.ui);
        self.ui.set_root(view(&self.app));
    }

    fn wait(&mut self) {
        let message = self.sent.recv_timeout(Duration::from_secs(10)).expect("a thread sends something");
        self.take(message);
    }

    fn answer(&mut self, response: Response<Msg>) {
        response.messages.into_iter().for_each(|message| self.take(message));
    }

    fn press(&mut self, name: &str) {
        let pressed = self.ui.activate_role(Role::Button, name);
        self.answer(pressed);
    }

    fn write(&mut self, words: &str) {
        let typed = self.ui.type_text(words);
        self.answer(typed);
    }

    fn shows(&mut self, words: &str) -> bool {
        self.ui.visible_texts().iter().any(|text| text == words)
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
    let mut driver = Driver::new(&path);
    assert!(driver.shows("Loading…"));
    driver.wait();
    driver.press("Add…");
    driver.write("Ada");
    assert!(!driver.shows("That isn't an email address"), "nothing's wrong until adding is tried");
    let entered = driver.ui.press(Key::Enter);
    driver.answer(entered);
    assert!(driver.shows("That isn't an email address"));
    assert_eq!(driver.ui.focused_key().as_deref(), Some("email"));
    driver.write("ada@example.com");
    assert!(!driver.shows("That isn't an email address"), "it goes once it's put right");
    driver.press("Add");
    assert_eq!(driver.app.status, Status::Saving);
    driver.wait();
    assert!(driver.shows("1 person") && driver.shows("ada@example.com"));

    let mut later = Driver::new(&path);
    later.wait();
    assert_eq!(*later.app.people, [person("Ada")]);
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
    driver.ui.focus_key("search");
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
    assert!(matches!(driver.app.status, Status::Failed(_)));
    assert!(driver.ui.by_role(Role::Button, "Add…").disabled);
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
    let mut ui = Ui::new(Size::new(480.0, 640.0), view(&driver.app)).with_measure(fonts.clone());
    ui.run(0.5);
    ui.render(2.0, &fonts, &Textures::new()).save_png(picture).expect("the picture saves");
    std::fs::remove_file(path).ok();
}
