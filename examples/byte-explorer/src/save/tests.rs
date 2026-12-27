use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;

use crate::document::{Changes, Snapshot};
use crate::save::{Opened, Run, journal_bytes, journal_for, open, save_as, save_with};
use crate::scratch::Scratch;
use crate::source::Source;

fn changed(opened: &Opened, changes: &[(u64, u8)]) -> Snapshot {
    Snapshot { source: opened.source.clone(), changes: Arc::new(Changes::from_iter(changes.iter().copied())) }
}

fn files_in(folder: &Path) -> usize {
    fs::read_dir(folder).map_or(0, Iterator::count)
}

#[test]
fn both_ways_of_saving_write_only_the_changes() {
    for largest_copied in [0, 100] {
        let scratch = Scratch::new("save");
        let path = scratch.file("some.bin", b"0123456789");
        let journals = scratch.path().join("journals");
        let opened = open(&path, Some(&journals)).unwrap();
        let snapshot = changed(&opened, &[(0, b'a'), (1, b'b'), (9, b'z')]);
        save_with(&path, opened.stamp, &snapshot, Some(&journals), largest_copied).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"ab2345678z");
        assert_eq!(files_in(&journals), 0);
        assert_eq!(files_in(scratch.path()), if largest_copied == 0 { 2 } else { 1 });
    }
}

#[test]
fn a_file_changed_elsewhere_is_left_alone() {
    let scratch = Scratch::new("elsewhere");
    let path = scratch.file("some.bin", b"0123456789");
    let opened = open(&path, None).unwrap();
    let snapshot = changed(&opened, &[(0, b'a')]);
    fs::write(&path, b"something longer").unwrap();
    assert!(save_with(&path, opened.stamp, &snapshot, None, 100).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"something longer");
}

#[test]
fn a_save_that_fails_leaves_the_file_and_no_rubbish() {
    let scratch = Scratch::new("fails");
    let path = scratch.file("some.bin", b"0123456789");
    let opened = open(&path, None).unwrap();
    let snapshot = changed(&opened, &[(0, b'a'), (50, b'b')]);
    assert!(save_with(&path, opened.stamp, &snapshot, None, 100).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"0123456789");
    assert_eq!(files_in(scratch.path()), 1);
}

#[test]
fn a_save_cut_short_is_finished_when_opened_again() {
    let scratch = Scratch::new("crash");
    let path = scratch.file("some.bin", b"0123456789");
    let journals = scratch.path().join("journals");
    fs::create_dir_all(&journals).unwrap();
    let runs = [
        Run { start: 1, before: b"12".to_vec(), after: b"ab".to_vec() },
        Run { start: 8, before: b"89".to_vec(), after: b"yz".to_vec() },
    ];
    let whole = journal_bytes(&path, 10, &runs);
    fs::write(journal_for(&path, &journals), &whole).unwrap();
    let mut file = OpenOptions::new().write(true).open(&path).unwrap();
    file.seek(SeekFrom::Start(1)).unwrap();
    file.write_all(b"a").unwrap();
    drop(file);

    open(&path, Some(&journals)).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"0ab34567yz");
    assert_eq!(files_in(&journals), 0);
}

#[test]
fn half_a_journal_means_the_file_was_never_touched() {
    let scratch = Scratch::new("half");
    let path = scratch.file("some.bin", b"0123456789");
    let journals = scratch.path().join("journals");
    fs::create_dir_all(&journals).unwrap();
    let whole = journal_bytes(&path, 10, &[Run { start: 1, before: b"1".to_vec(), after: b"a".to_vec() }]);
    for cut in [0, 5, 30, whole.len() - 1] {
        fs::write(journal_for(&path, &journals), &whole[..cut]).unwrap();
        open(&path, Some(&journals)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"0123456789");
        assert_eq!(files_in(&journals), 0);
    }
}

#[test]
fn a_journal_for_a_file_since_changed_is_not_used() {
    let scratch = Scratch::new("since");
    let path = scratch.file("some.bin", b"0X23456789");
    let journals = scratch.path().join("journals");
    fs::create_dir_all(&journals).unwrap();
    let whole = journal_bytes(&path, 10, &[Run { start: 1, before: b"1".to_vec(), after: b"a".to_vec() }]);
    fs::write(journal_for(&path, &journals), &whole).unwrap();
    open(&path, Some(&journals)).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"0X23456789");
}

#[test]
fn saving_as_leaves_the_first_file() {
    let scratch = Scratch::new("as");
    let path = scratch.file("some.bin", b"0123456789");
    let target = scratch.path().join("other.bin");
    let opened = open(&path, None).unwrap();
    let snapshot = changed(&opened, &[(3, b'!')]);
    save_as(&target, Some((&path, opened.stamp)), &snapshot).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"0123456789");
    assert_eq!(fs::read(&target).unwrap(), b"012!456789");
}

#[test]
fn what_was_never_a_file_can_be_saved_as_one() {
    let scratch = Scratch::new("held");
    let target = scratch.file("there.bin", b"already");
    let snapshot = Snapshot { source: Source::held(*b"abc"), changes: Arc::new(Changes::from([(1, b'?')])) };
    save_as(&target, None, &snapshot).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"a?c");
    assert_eq!(files_in(scratch.path()), 1);
}
