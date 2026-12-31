use guipui::paint::image::Pixmap;
use png::{BitDepth, ColorType};

fn encoded(color: ColorType, depth: BitDepth, data: &[u8], palette: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
    encoder.set_color(color);
    encoder.set_depth(depth);
    if let Some((colors, alphas)) = palette {
        encoder.set_palette(colors.to_vec());
        encoder.set_trns(alphas.to_vec());
    }
    encoder.write_header().unwrap().write_image_data(data).unwrap();
    bytes
}

#[test]
fn every_kind_of_png_loads() {
    let decoded = |bytes: Vec<u8>| Pixmap::decode(&bytes).unwrap().data;
    let eight = BitDepth::Eight;
    let full = [10, 20, 30, 255, 40, 50, 60, 255];
    assert_eq!(decoded(encoded(ColorType::Rgba, eight, &full, None)), full);
    assert_eq!(decoded(encoded(ColorType::Rgb, eight, &[10, 20, 30, 40, 50, 60], None)), full);
    let gray = [7, 7, 7, 255, 9, 9, 9, 255];
    assert_eq!(decoded(encoded(ColorType::Grayscale, eight, &[7, 9], None)), gray);
    assert_eq!(decoded(encoded(ColorType::GrayscaleAlpha, eight, &[7, 1, 9, 2], None)), [7, 7, 7, 1, 9, 9, 9, 2]);
    let palette = Some((&[10, 20, 30, 40, 50, 60][..], &[255, 128][..]));
    let seen = [10, 20, 30, 255, 40, 50, 60, 128];
    assert_eq!(decoded(encoded(ColorType::Indexed, eight, &[0, 1], palette)), seen);
    assert_eq!(decoded(encoded(ColorType::Indexed, BitDepth::One, &[0b0100_0000], palette)), seen);
    assert_eq!(
        decoded(encoded(ColorType::Rgb, BitDepth::Sixteen, &[10, 0, 20, 0, 30, 0, 40, 0, 50, 0, 60, 0], None)),
        full
    );
}

const FORMATS: [(&str, &[u8]); 4] = [
    ("jpeg", include_bytes!("pictures/four.jpg")),
    ("webp", include_bytes!("pictures/four.webp")),
    ("lossless webp", include_bytes!("pictures/clear.webp")),
    ("gif", include_bytes!("pictures/four.gif")),
];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

fn near(found: [u8; 4], wanted: [u8; 4]) -> bool {
    found.iter().zip(wanted).all(|(found, wanted)| found.abs_diff(wanted) < 12)
}

/// Of a picture of four squares, as they're read.
fn squares(picture: &Pixmap) -> [[u8; 4]; 4] {
    let (left, top) = (picture.width / 4, picture.height / 4);
    [(left, top), (left * 3, top), (left, top * 3), (left * 3, top * 3)].map(|(column, row)| picture.pixel(column, row))
}

#[test]
fn other_kinds_of_picture_load() {
    for (name, bytes) in FORMATS {
        let picture = Pixmap::decode(bytes).unwrap_or_else(|why| panic!("{name}: {why}"));
        assert_eq!((picture.width, picture.height), (32, 16), "{name}");
        let last = if name == "lossless webp" { [0, 0, 0, 0] } else { WHITE };
        for (found, wanted) in squares(&picture).into_iter().zip([RED, GREEN, BLUE, last]) {
            assert!(near(found, wanted), "{name}: {found:?} for {wanted:?}");
        }
    }
}

#[test]
fn photos_are_the_right_way_up() {
    let turned: [&[u8]; 8] = [
        include_bytes!("pictures/turned1.jpg"),
        include_bytes!("pictures/turned2.jpg"),
        include_bytes!("pictures/turned3.jpg"),
        include_bytes!("pictures/turned4.jpg"),
        include_bytes!("pictures/turned5.jpg"),
        include_bytes!("pictures/turned6.jpg"),
        include_bytes!("pictures/turned7.jpg"),
        include_bytes!("pictures/turned8.jpg"),
    ];
    for (place, bytes) in turned.into_iter().enumerate() {
        let picture = Pixmap::decode(bytes).unwrap();
        assert_eq!((picture.width, picture.height), (32, 16), "{}", place + 1);
        for (found, wanted) in squares(&picture).into_iter().zip([RED, GREEN, BLUE, WHITE]) {
            assert!(near(found, wanted), "{}: {found:?} for {wanted:?}", place + 1);
        }
    }
}

#[test]
fn a_gif_whose_first_frame_is_a_part_of_it_keeps_its_size() {
    let picture = Pixmap::decode(include_bytes!("pictures/part.gif")).unwrap();
    assert_eq!((picture.width, picture.height), (32, 16));
    assert_eq!(picture.pixel(0, 0)[3], 0);
    assert!(near(picture.pixel(20, 10), RED));
}

#[test]
fn a_broken_picture_is_an_error() {
    assert!(Pixmap::decode(b"").is_err());
    assert!(Pixmap::decode(b"something else").is_err());
    for (name, bytes) in FORMATS {
        assert!(Pixmap::decode(&bytes[..12]).is_err(), "{name}");
        for place in 0..bytes.len() {
            let mut broken = bytes.to_vec();
            broken[place] ^= 0xFF;
            drop(Pixmap::decode(&broken));
            drop(Pixmap::decode(&bytes[..place]));
        }
    }
}
