use guipui::element::{Element, column, row};
use guipui::event::{Event, FilesOver, Response};
use guipui::file::File;
use guipui::geometry::{Axis, Insets, Point, Size};
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Over(&'static str, Option<Point>),
    Away(&'static str),
    Got(&'static str, Vec<File>, Option<Point>),
}

fn taker(name: &'static str) -> Element<Msg> {
    column()
        .key(name)
        .size(100, 100)
        .on_files_over(move |over| over.map_or(Msg::Away(name), |over| Msg::Over(name, over.position)))
        .on_drop(move |files, over| Msg::Got(name, files.to_vec(), over.position))
}

fn at(x: f32) -> Option<Point> {
    Some(Point::new(x, 50.0))
}

fn ui(over: Option<Element<Msg>>) -> Ui<Msg> {
    let page = row().size(300, 100).child(taker("left")).child(taker("right")).child(over);
    Ui::new(Size::new(300.0, 100.0), page)
}

fn over(ui: &mut Ui<Msg>, x: f32) -> Response<Msg> {
    ui.handle(Event::FilesOver { position: at(x) })
}

#[test]
fn files_go_to_whatever_they_are_over() {
    let mut ui = ui(None);
    assert_eq!(over(&mut ui, 50.0).messages, [Msg::Over("left", at(50.0))]);
    assert!(over(&mut ui, 50.0).messages.is_empty(), "they haven't moved");
    assert_eq!(over(&mut ui, 60.0).messages, [Msg::Over("left", at(60.0))]);
    assert_eq!(over(&mut ui, 150.0).messages, [Msg::Away("left"), Msg::Over("right", at(50.0))]);
    let away = over(&mut ui, 250.0);
    assert_eq!((away.messages, away.consumed), (vec![Msg::Away("right")], false));
    over(&mut ui, 50.0);
    let files = vec![File::held("a.txt", *b"hello"), File::at("/tmp/b.PNG")];
    let dropped = Event::FilesDropped { position: Some(Point::new(50.0, 50.0)), files: files.clone() };
    assert_eq!(ui.handle(dropped).messages, [Msg::Away("left"), Msg::Got("left", files, at(50.0))]);
    let missed = Event::FilesDropped { position: Some(Point::new(250.0, 50.0)), files: Vec::new() };
    assert_eq!(ui.handle(missed), Response::ignored());
}

#[test]
fn a_system_that_cannot_say_where_still_drops_somewhere() {
    let mut ui = ui(None);
    let files = vec![File::held("a.txt", *b"hello")];
    let dropped = Event::FilesDropped { position: None, files: files.clone() };
    assert_eq!(ui.handle(dropped).messages, [Msg::Got("right", files, None)]);
}

#[test]
fn what_covers_a_place_keeps_files_from_it() {
    let cover = column().absolute().size(300, 100).blocks_pointer(true);
    let mut ui = ui(Some(cover));
    assert!(!over(&mut ui, 50.0).consumed);
}

#[test]
fn a_file_says_what_it_is() {
    let held = File::held("notes.TXT", *b"hello");
    assert_eq!((held.name(), held.extension().as_deref(), held.size()), ("notes.TXT", Some("txt"), Some(5)));
    assert_eq!((held.read().unwrap(), held.path()), (b"hello".to_vec(), None));
    let path = std::env::temp_dir().join(format!("guipui-file-{}.txt", std::process::id()));
    std::fs::write(&path, "four").unwrap();
    let file = File::at(&path);
    assert_eq!((file.size(), file.read().unwrap()), (Some(4), b"four".to_vec()));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn everything_around_files_hears_where_they_are_on_itself() {
    let along = |over: Option<&FilesOver>| over.and_then(|over| over.along(Axis::Horizontal));
    let inner = column().size(100, 100).on_drop(|_, _| None::<f32>);
    let page = row().size(200, 100).padding(Insets { left: 50.0, ..Insets::ZERO }).on_files_over(along).child(inner);
    let mut ui: Ui<f32> = Ui::new(Size::new(300.0, 100.0), row().size(300, 100).child(page));
    let over = ui.handle(Event::FilesOver { position: at(100.0) });
    assert_eq!((over.messages, over.consumed), (vec![0.5], true));
}
