use crate::format::Format;
use crate::highlight::{Highlight, Tint, top_at};

fn highlight(id: u64, start: u64, end: u64, name: &str) -> Highlight {
    Highlight { id, start, end, tint: Tint::Teal, format: Format::Base64, name: name.to_owned() }
}

#[test]
fn the_last_one_is_on_top() {
    let all = [highlight(1, 0, 10, ""), highlight(2, 4, 6, "")];
    assert_eq!(top_at(&all, 0), Some(0));
    assert_eq!(top_at(&all, 5), Some(1));
    assert_eq!(top_at(&all, 6), Some(0));
    assert_eq!(top_at(&all, 10), None);
}
