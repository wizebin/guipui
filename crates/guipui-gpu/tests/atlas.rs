use std::sync::Arc;

use guipui_gpu::atlas::Atlas;

#[test]
fn a_full_atlas_grows_and_keeps_what_it_packed() {
    let mut atlas = Atlas::new(16);
    let first = Arc::new(1u8);
    let entry = atlas.entry(&first, 6, 6, |_, _| [255, 0, 0, 255]).expect("room for one");
    let second = Arc::new(2u8);
    assert!(atlas.entry(&second, 14, 14, |_, _| [0, 0, 255, 255]).is_none(), "no room left");
    assert!(atlas.grow(32));
    assert_eq!(atlas.entry(&first, 6, 6, |_, _| [0; 4]), Some(entry), "still where it was");
    let at = ((entry.y * atlas.size + entry.x) * 4) as usize;
    assert_eq!(&atlas.pixels[at..at + 4], &[255, 0, 0, 255], "and still drawn");
    assert!(atlas.entry(&second, 14, 14, |_, _| [0, 0, 255, 255]).is_some(), "room now");
    assert!(!atlas.grow(32), "no bigger than the limit");
}
