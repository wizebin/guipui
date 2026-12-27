use crate::document::Document;
use crate::source::Source;

fn document() -> Document {
    Document::new("test", None, Source::held(*b"abcdefgh"))
}

fn shown(document: &Document) -> Vec<u8> {
    document.now().bytes(0..document.length()).unwrap()
}

#[test]
fn overwriting_can_be_undone_and_done_again() {
    let mut document = document();
    document.overwrite(2, b"XY", false).unwrap();
    document.overwrite(3, b"Z", false).unwrap();
    assert_eq!(shown(&document), b"abXZefgh");
    assert_eq!(document.changed(), 2);
    assert_eq!(document.undo().unwrap(), Some(3..4));
    assert_eq!(shown(&document), b"abXYefgh");
    assert_eq!(document.undo().unwrap(), Some(2..4));
    assert_eq!(shown(&document), b"abcdefgh");
    assert_eq!(document.changed(), 0);
    assert_eq!(document.undo().unwrap(), None);
    document.redo().unwrap();
    document.redo().unwrap();
    assert_eq!(shown(&document), b"abXZefgh");
    assert_eq!(document.redo().unwrap(), None);
}

#[test]
fn a_new_change_forgets_what_was_undone() {
    let mut document = document();
    document.overwrite(0, b"1", false).unwrap();
    document.undo().unwrap();
    document.overwrite(1, b"2", false).unwrap();
    assert!(!document.can_redo());
    assert_eq!(shown(&document), b"a2cdefgh");
}

#[test]
fn both_halves_of_a_byte_are_one_step() {
    let mut document = document();
    document.overwrite(0, &[0x41], false).unwrap();
    document.overwrite(1, &[0x32], false).unwrap();
    document.overwrite(1, &[0x35], true).unwrap();
    assert_eq!(&shown(&document)[..2], &[0x41, 0x35]);
    document.undo().unwrap();
    assert_eq!(shown(&document), b"Abcdefgh");
}

#[test]
fn typing_a_byte_back_is_no_change() {
    let mut document = document();
    document.overwrite(4, b"!", false).unwrap();
    document.overwrite(4, b"e", false).unwrap();
    assert_eq!(document.changed(), 0);
    assert!(document.can_undo());
}

#[test]
fn nothing_is_written_past_the_end() {
    let mut document = document();
    document.overwrite(6, b"12345", false).unwrap();
    assert_eq!(shown(&document), b"abcdef12");
    document.overwrite(8, b"1", false).unwrap();
    document.overwrite(u64::MAX, b"1", false).unwrap();
    assert_eq!(shown(&document), b"abcdef12");
}

#[test]
fn undoing_after_a_save_is_a_change_again() {
    let mut document = document();
    document.overwrite(0, b"Z", false).unwrap();
    document.saved(Source::held(*b"Zbcdefgh"));
    assert_eq!(document.changed(), 0);
    document.undo().unwrap();
    assert_eq!(shown(&document), b"abcdefgh");
    assert_eq!(document.changed(), 1);
}
