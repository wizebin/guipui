use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSData, NSString};

fn names(kind: &str) -> Vec<&str> {
    match kind {
        "image/svg+xml" => vec!["public.svg-image", kind],
        "image/png" => vec!["public.png", kind],
        "text/html" => vec!["public.html", kind],
        _ => vec![kind],
    }
}

fn read_from(board: &NSPasteboard, kind: &str) -> Option<Vec<u8>> {
    names(kind).into_iter().find_map(|name| Some(board.dataForType(&NSString::from_str(name))?.to_vec()))
}

fn write_to(board: &NSPasteboard, text: &str, kinds: &[(&str, &[u8])]) {
    board.clearContents();
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    for (kind, bytes) in kinds {
        for name in names(kind) {
            board.setData_forType(Some(&NSData::with_bytes(bytes)), &NSString::from_str(name));
        }
    }
}

pub fn read_kind(kind: &str) -> Option<Vec<u8>> {
    read_from(&NSPasteboard::generalPasteboard(), kind)
}

pub fn write_kinds(text: &str, kinds: &[(&str, &[u8])]) {
    write_to(&NSPasteboard::generalPasteboard(), text, kinds);
}

#[cfg(test)]
mod tests {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::NSString;

    use super::{read_from, write_to};

    #[test]
    fn a_picture_is_there_under_the_names_other_applications_use() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        write_to(&board, "<svg/>", &[("image/svg+xml", b"<svg/>")]);
        assert_eq!(read_from(&board, "image/svg+xml").as_deref(), Some(b"<svg/>".as_slice()));
        assert!(board.dataForType(&NSString::from_str("public.svg-image")).is_some());
        assert_eq!(board.stringForType(unsafe { NSPasteboardTypeString }).expect("text too").to_string(), "<svg/>");
        assert_eq!(read_from(&board, "image/png"), None);
        write_to(&board, "words", &[]);
        assert_eq!(read_from(&board, "image/svg+xml"), None, "the last thing copied has gone");
    }
}
