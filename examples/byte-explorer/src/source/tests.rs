use std::fs::File;

use crate::scratch::Scratch;
use crate::source::Source;

#[test]
fn reads_parts_and_stops_at_the_end() {
    let scratch = Scratch::new("source");
    let path = scratch.file("some.bin", b"0123456789");
    for source in [Source::held(*b"0123456789"), Source::disk(File::open(path).unwrap()).unwrap()] {
        let mut room = [0u8; 4];
        assert_eq!(source.length(), 10);
        assert_eq!(source.read(3, &mut room).unwrap(), 4);
        assert_eq!(&room, b"3456");
        assert_eq!(source.read(8, &mut room).unwrap(), 2);
        assert_eq!(&room[..2], b"89");
        assert_eq!(source.read(10, &mut room).unwrap(), 0);
        assert_eq!(source.read(u64::MAX, &mut room).unwrap(), 0);
    }
}
