use std::fs;
use std::path::Path;

use crate::format::Format;
use crate::highlight::{Highlight, Tint};
use crate::scratch::Scratch;
use crate::store::{keep, load, named_for, read, write};

fn highlight(id: u64, start: u64, end: u64, name: &str) -> Highlight {
    Highlight { id, start, end, tint: Tint::Teal, format: Format::Base64, name: name.to_owned() }
}

#[test]
fn highlights_are_kept_for_each_file() {
    let scratch = Scratch::new("store");
    let one = Highlight { id: 1, start: 2, end: 4, tint: Tint::Pink, format: Format::Octal, name: "One".to_owned() };
    let (first, second) = (Path::new("/some/first"), Path::new("/some/second"));
    keep(scratch.path(), first, std::slice::from_ref(&one)).unwrap();
    assert_eq!(load(scratch.path(), first), [one]);
    assert_eq!(load(scratch.path(), second), []);
    keep(scratch.path(), first, &[]).unwrap();
    keep(scratch.path(), first, &[]).unwrap();
    assert_eq!(load(scratch.path(), first), []);
    assert_eq!(fs::read_dir(scratch.path().join("highlights")).unwrap().count(), 0);
}

#[test]
fn names_do_not_change_between_versions() {
    assert_eq!(named_for(Path::new("foobar"), "txt"), "85944171f73967e8.txt");
}

#[test]
fn written_and_read_back() {
    let all = [
        highlight(1, 0, 4, "The start"),
        highlight(2, 9, 21_474_836_480, "two\nlines \\n, 名前"),
        highlight(3, 5, 6, ""),
    ];
    let text = write("/a folder/some\nfile", &all);
    assert_eq!(read(&text, "/a folder/some\nfile").unwrap(), all);
    assert_eq!(read(&text, "/another"), None);
}

#[test]
fn lines_that_make_no_sense_are_left_out() {
    let text =
        "byte explorer highlights 1\nfile\n1 2 Teal hex good\n2 1 Teal hex backwards\n1 2 Mud hex colour\nwords\n\n";
    let names: Vec<String> = read(text, "file").unwrap().into_iter().map(|it| it.name).collect();
    assert_eq!(names, ["good"]);
    assert_eq!(read("", "file"), None);
}
